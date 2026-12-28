//! The terminal below the files: PowerShell that goes along with the folder on screen.
//!
//! This file opens and closes it, `keys` says what is typed, `draw` how it looks, and `mouse` selects text.

mod draw;
mod keys;
mod mouse;

use std::ops::Range;

use backend_core::{items::ItemPath, navigation::Place};
use backend_engine::terminal::{self, Cursor, History, News, Terminal};
use gpui::{
    AnyElement, AppContext, Bounds, ClipboardItem, Context, Entity, FocusHandle, IntoElement, ParentElement, Pixels,
    Point, Styled, Subscription, Task, Window, div, px,
};

use super::{MainWindow, words::no_terminal};
use crate::app::{self, Backend, Command, Run};

/// The size until the first frame says how much room there is.
const FIRST_SIZE: (u16, u16) = (100, 12);

/// One running terminal and what is on the screen of it.
pub struct TerminalView {
    run: Run,
    focus: FocusHandle,
    terminal: Terminal,
    /// PowerShell takes a second to start.
    has_begun: bool,
    /// Lines between the end and what is shown.
    scrolled: f32,
    /// Both ends of what is selected, the one that moves last.
    selected: Option<[Cursor; 2]>,
    is_selecting: bool,
    /// What an input method shows before it is typed.
    composing: String,
    /// Where the letters are, since the last frame.
    grid: Grid,
    _keys: Subscription,
    _news: Task<()>,
}

/// Where on the window a letter is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Grid {
    bounds: Bounds<Pixels>,
    /// Of one letter.
    cell: gpui::Size<Pixels>,
    columns: u16,
    rows: u16,
    /// The number of the first line that is shown.
    first: usize,
}

impl TerminalView {
    fn new(
        run: Run,
        opened: (Terminal, backend_engine::Running<News>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (terminal, news) = opened;
        let focus = cx.focus_handle();
        let (this, own_focus) = (cx.weak_entity(), focus.clone());
        // Before everything else, because Tab, Escape and the arrows belong to the terminal here.
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if own_focus.is_focused(window) {
                // The terminal may be closing.
                let _ = this.update(cx, |this, cx| this.key(event, window, cx));
            }
        });
        let heard = cx.spawn_in(window, async move |this, cx| {
            while let Some(news) = news.next().await {
                let shown = this.update_in(cx, |this, window, cx| match news {
                    News::Changed => {
                        this.has_begun = true;
                        cx.notify();
                    }
                    News::Failed(code) => {
                        (this.run.clone())(Command::Tell(no_terminal(code)), window, cx);
                        cx.emit(Wants::End);
                    }
                    News::Ended => cx.emit(Wants::End),
                });
                if shown.is_err() {
                    return;
                }
            }
        });
        Self {
            run,
            focus,
            terminal,
            has_begun: false,
            scrolled: 0.,
            selected: None,
            is_selecting: false,
            composing: String::new(),
            grid: Grid::default(),
            _keys: keys,
            _news: heard,
        }
    }

    /// Types this. The end comes into view, and nothing stays selected.
    fn type_text(&mut self, text: &str, cx: &mut Context<Self>) {
        (self.scrolled, self.selected) = (0., None);
        self.terminal.type_text(text);
        cx.notify();
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            (self.scrolled, self.selected) = (0., None);
            self.terminal.paste(&text);
            cx.notify();
        }
    }

    /// Puts the selected text on the clipboard. False when nothing is selected.
    fn copy(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(text) = self.selected_text() else { return false };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.selected = None;
        cx.notify();
        true
    }

    fn selected_text(&self) -> Option<String> {
        let (start, end) = self.selection()?;
        let lines = self.terminal.look(|screen| {
            let parts = (start.row..=end.row).map(|row| screen.text(row, part_of(row, start, end)));
            parts.collect::<Vec<_>>()
        });
        Some(lines.join("\r\n"))
    }

    /// The first selected place and the one behind the last.
    fn selection(&self) -> Option<(Cursor, Cursor)> {
        let [one, other] = self.selected?;
        let (start, end) = if (one.row, one.column) <= (other.row, other.column) { (one, other) } else { (other, one) };
        (start != end).then_some((start, end))
    }

    /// How many lines can be scrolled back.
    fn history(&self) -> usize {
        self.terminal.look(|screen| screen.history())
    }

    fn scroll_by(&mut self, lines: f32, cx: &mut Context<Self>) {
        self.scrolled = (self.scrolled + lines).clamp(0., self.history() as f32);
        cx.notify();
    }

    /// Follows the room that there is, and says which line comes first.
    fn fit(&mut self, bounds: Bounds<Pixels>, cell: gpui::Size<Pixels>) {
        let count = |room: Pixels, one: Pixels| (room / one).floor().clamp(1., 1000.) as u16;
        let (columns, rows) = (count(bounds.size.width, cell.width), count(bounds.size.height, cell.height));
        if (columns, rows) != (self.grid.columns, self.grid.rows) {
            self.terminal.resize(columns, rows);
        }
        let first = self.history().saturating_sub(self.scrolled.round() as usize);
        self.grid = Grid { bounds, cell, columns, rows, first };
    }

    /// The place at a point of the window, the nearest one when it is outside.
    fn place_at(&self, at: Point<Pixels>) -> Cursor {
        let Grid { bounds, cell, columns, rows, first } = self.grid;
        let inside = at - bounds.origin;
        let column = (inside.x / cell.width.max(px(1.))).round().clamp(0., f32::from(columns));
        let row = (inside.y / cell.height.max(px(1.))).floor().clamp(0., f32::from(rows.max(1) - 1));
        Cursor { column: column as usize, row: first + row as usize }
    }
}

/// What the window does with the panel.
enum Wants {
    Hide,
    /// PowerShell has ended, or should.
    End,
}

impl gpui::EventEmitter<Wants> for TerminalView {}

/// Which columns of a line lie between the two ends.
fn part_of(row: usize, start: Cursor, end: Cursor) -> Range<usize> {
    let from = if row == start.row { start.column } else { 0 };
    from..if row == end.row { end.column } else { usize::MAX }
}

/// What the window knows about its terminal.
#[derive(Default)]
pub(super) struct TerminalPanel {
    view: Option<(Entity<TerminalView>, Subscription)>,
    /// It goes on while it is hidden.
    is_shown: bool,
}

impl MainWindow {
    /// Shows the terminal, or hides it when the keyboard is in it already. What runs in it goes on.
    pub(super) fn toggle_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.terminal.is_shown && self.is_in_terminal(window, cx) {
            return self.hide_terminal(window, cx);
        }
        if self.terminal.view.is_none() && !self.start_terminal(window, cx) {
            return;
        }
        self.terminal.is_shown = true;
        self.follow_in_terminal(cx);
        if let Some((view, _)) = &self.terminal.view {
            view.read(cx).focus.clone().focus(window, cx);
        }
        cx.notify();
    }

    /// Whether there is one now.
    fn start_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let folder = self.terminal_folder().or_else(|| Backend::engine(cx).shell.home_folder());
        // An app that runs from a folder leaves nothing on this PC.
        let history = if app::is_portable(cx) { History::NotKept } else { History::Kept };
        let opened = folder.and_then(|folder| terminal::open(&folder, FIRST_SIZE, history).ok());
        let Some(opened) = opened else {
            self.tell(no_terminal("failed"), window, cx);
            return false;
        };
        let run = self.run.clone();
        let view = cx.new(|cx| TerminalView::new(run, opened, window, cx));
        let heard = cx.subscribe_in(&view, window, |this, _, wants: &Wants, window, cx| match wants {
            Wants::Hide => this.hide_terminal(window, cx),
            Wants::End => this.end_terminal(window, cx),
        });
        self.terminal.view = Some((view, heard));
        true
    }

    pub(super) fn hide_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.terminal.is_shown = false;
        self.focus_pane(window, cx);
        cx.notify();
    }

    /// Ends PowerShell and everything that runs in it.
    pub(super) fn end_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let had_keyboard = self.is_in_terminal(window, cx);
        self.terminal = TerminalPanel::default();
        if had_keyboard {
            self.focus_pane(window, cx);
        }
        cx.notify();
    }

    /// The window shows another folder. The terminal goes there as soon as it can.
    pub(super) fn follow_in_terminal(&self, cx: &Context<Self>) {
        if let (Some((view, _)), Some(folder)) = (&self.terminal.view, self.terminal_folder()) {
            view.read(cx).terminal.follow(&folder);
        }
    }

    /// Whether the keyboard is in the terminal.
    pub(super) fn is_in_terminal(&self, window: &Window, cx: &Context<Self>) -> bool {
        self.terminal.view.as_ref().is_some_and(|(view, _)| view.read(cx).focus.is_focused(window))
    }

    fn terminal_folder(&self) -> Option<ItemPath> {
        match &self.active_panes()?.active().current().place {
            Place::Folder(folder) => Some(folder.clone()),
            _ => None,
        }
    }

    /// Below the files, as high as the user set but never more than half of the sheet.
    pub(super) fn terminal_panel(&self, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let (view, _) = self.terminal.view.as_ref().filter(|_| self.terminal.is_shown)?;
        let height = Backend::engine(cx).settings.read(|settings| settings.terminal_height).clamp(120, 600);
        let most = window.viewport_size().height * 0.5;
        Some(
            div()
                .flex_none()
                .h(px(f32::from(height)).min(most))
                .px(px(14.))
                .pb(px(14.))
                .child(view.clone())
                .into_any_element(),
        )
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/window/terminal.rs"]
mod tests;
