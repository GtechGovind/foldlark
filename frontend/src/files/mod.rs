//! Shows one folder: rows or icons, selecting, dragging and renaming in place.
//!
//! The engine sends finished rows, and the view keeps the last ones. What the user does is
//! spread over `input`, and `draw` puts it on screen.

mod draw;
mod filter;
mod input;
mod lines;
mod rows;
#[cfg(test)]
#[path = "../../tests/unit/files.rs"]
mod tests;
#[cfg(test)]
#[path = "../../tests/unit/files/change.rs"]
mod tests_change;
#[cfg(test)]
#[path = "../../tests/unit/files/groups.rs"]
mod tests_groups;
#[cfg(test)]
#[path = "../../tests/unit/files/select.rs"]
mod tests_select;
#[cfg(test)]
#[path = "../../tests/unit/files/show.rs"]
mod tests_show;
#[cfg(test)]
#[path = "../../tests/unit/files/work.rs"]
mod tests_work;
pub mod words;

use backend_core::{
    items::{Item, ItemKind, ItemPath, Jump, SavedSelection, Selection, SortOrder},
    navigation::{Place, Visit},
};
use backend_engine::files::{Look, OpenFolder, Rows};
use gpui::{
    AnyWindowHandle, App, Context, FocusHandle, Focusable, InteractiveElement, IntoElement, ParentElement, Render,
    ScrollStrategy, Styled, Subscription, Task, UniformListScrollHandle, Window, div, point, px,
};

use crate::{
    app::{Backend, Command, Run},
    files::{
        draw::header::Columns, draw::pictures::Pictures, draw::states::State, filter::FilterBar, input::mouse::Pointer,
        input::rename::Renaming,
    },
};

/// The smallest, usual and largest icons, in pixels.
const ICONS: [f32; 3] = [48., 96., 256.];

/// One pane that shows a folder or the Recycle Bin.
pub struct FolderView {
    place: Place,
    run: Run,
    focus: FocusHandle,
    window: AnyWindowHandle,

    folder: Option<OpenFolder>,
    /// Reads the folder's events. Dropping it cancels the work.
    reader: Task<()>,
    state: State,
    /// Later changes will not appear by themselves.
    not_watched: bool,
    rows: Rows,
    look: Look,
    /// The next rows are in another order, so their old scroll means nothing.
    look_changed: bool,

    selection: Selection,
    selected_size: u64,
    jump: Jump,
    /// The scroll and selection to put back once the rows are here.
    restore: Option<(f32, SavedSelection)>,
    /// An item to select when it appears, and whether to rename it.
    awaited: Option<(String, bool)>,

    scroll: UniformListScrollHandle,
    /// How wide the list was drawn. Icons need it to know how many fit.
    width: f32,
    /// The size of the icons, or `None` for rows.
    icons: Option<f32>,
    last_icons: f32,
    endings: bool,
    columns: Columns,
    clock_offset: i64,

    pictures: Pictures,
    filter: Option<FilterBar>,
    renaming: Option<Renaming>,
    pointer: Pointer,
    _release: Subscription,
}

impl FolderView {
    pub fn new(place: Place, run: Run, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let engine = Backend::engine(cx);
        let mut look = Look::default();
        (look.show.hidden, look.is_grouped) =
            engine.settings.read(|settings| (settings.show_hidden, settings.group_by_date));
        let mut view = Self {
            place,
            run,
            focus: cx.focus_handle(),
            window: window.window_handle(),
            folder: None,
            reader: Task::ready(()),
            state: State::Loading { is_slow: false },
            not_watched: false,
            rows: Rows::default(),
            look,
            look_changed: false,
            selection: Selection::default(),
            selected_size: 0,
            jump: Jump::default(),
            restore: None,
            awaited: None,
            scroll: UniformListScrollHandle::new(),
            // A guess until the first frame.
            width: 800.,
            icons: None,
            last_icons: ICONS[1],
            endings: true,
            columns: Columns::default(),
            clock_offset: engine.files.clock_offset(),
            pictures: Pictures::default(),
            filter: None,
            renaming: None,
            pointer: Pointer::default(),
            _release: cx.on_release(|this, cx| this.pictures.clear(None, cx)),
        };
        view.load(window, cx);
        view
    }

    /// Shows `visit.place`, then puts back its scroll and selection.
    pub fn open(&mut self, visit: &Visit, window: &mut Window, cx: &mut Context<Self>) {
        self.place = visit.place.clone();
        self.restore = Some((visit.scroll, visit.selection.clone()));
        self.awaited = None;
        self.look.filter.clear();
        self.filter = None;
        self.renaming = None;
        self.pointer = Pointer::default();
        self.load(window, cx);
    }

    /// The scroll and selection to keep in the history when leaving.
    pub fn position(&self) -> (f32, SavedSelection) {
        // Not put back yet, because the folder is still being read or could not be.
        if let Some(waiting) = &self.restore {
            return waiting.clone();
        }
        (self.scrolled(), self.selection.save(&self.rows.items))
    }

    /// Full paths of the selected items, in the order shown.
    pub fn selected(&self) -> Vec<ItemPath> {
        self.selection.selected(&self.rows.visible).filter_map(|item| self.path(item)).collect()
    }

    /// Selects this item by its name when it appears, and scrolls to it. With `rename`, starts renaming it.
    pub fn select_name(&mut self, name: String, rename: bool, cx: &mut Context<Self>) {
        self.restore = None;
        self.awaited = Some((name, rename));
        let (this, window) = (cx.weak_entity(), self.window);
        cx.defer(move |cx| {
            // The window or the pane may be closing. Then there is nothing to select.
            let _ = window.update(cx, |_, window, cx| this.update(cx, |this, cx| this.find_awaited(window, cx)));
        });
    }

    /// What the buttons above the files show as chosen.
    pub fn view(&self) -> ShownAs {
        ShownAs { icons: self.icons.is_some(), order: self.look.order, is_grouped: self.look.is_grouped }
    }

    /// The one selected item, for the panel beside the files.
    pub fn only_selected(&self) -> Option<(ItemPath, Item)> {
        let mut selected = self.selection.selected(&self.rows.visible);
        let item = selected.next().filter(|_| self.selection.count() == 1)?;
        Some((self.path(item)?, self.rows.items[item].clone()))
    }

    /// Up to `count` files that `fits`, around the one that has the keyboard and with it, in the order shown.
    pub fn around(&self, count: usize, fits: impl Fn(&Item) -> bool) -> Vec<(ItemPath, Item)> {
        // More are not looked at, so that a very large folder does not hold up the window.
        const MOST: usize = 2000;
        let visible = &self.rows.visible;
        let Some(here) = self.selection.focused_row(visible) else { return Vec::new() };
        let fits = |row: &usize| fits(&self.rows.items[visible[*row]]);
        let mut before: Vec<_> = (0..here).rev().take(MOST).filter(fits).take(count).collect();
        let mut rows: Vec<_> = (here..visible.len()).take(MOST).filter(fits).take(count).collect();
        // The one in the middle, unless one of the ends is near.
        before.truncate((count / 2).max(count.saturating_sub(rows.len())));
        rows.splice(0..0, before.into_iter().rev());
        rows.truncate(count);
        let of = |row: usize| Some((self.path(visible[row])?, self.rows.items[visible[row]].clone()));
        rows.into_iter().filter_map(of).collect()
    }

    /// What the status bar and the menus need to know.
    pub fn facts(&self) -> FolderFacts {
        FolderFacts {
            shown: self.rows.visible.len(),
            filtered_out: self.rows.filtered_out,
            selected: self.selection.count(),
            selected_size: self.selected_size,
            is_filtered: self.rows.filtered_out > 0,
            is_loading: matches!(self.state, State::Loading { .. }),
        }
    }

    /// Puts the keyboard in the list.
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
    }

    /// Call it after every change, so the status bar never has to count.
    fn selection_changed(&mut self, cx: &mut Context<Self>) {
        let items = self.selection.selected(&self.rows.visible).map(|item| &self.rows.items[item]);
        self.selected_size = items.map(|item| item.size).sum();
        cx.notify();
    }

    /// Asks the engine for rows in the current look.
    fn look_again(&mut self, cx: &mut Context<Self>) {
        self.look_changed = true;
        if let Some(folder) = &self.folder {
            folder.look(self.look.clone());
        }
        cx.notify();
    }

    /// Asks the window. It may read this view to answer, so it runs once we are done.
    fn ask(&self, command: Command, window: &Window, cx: &mut App) {
        let run = self.run.clone();
        window.defer(cx, move |window, cx| run(command, window, cx));
    }

    /// The full path of an item, by its position in the item list.
    fn path(&self, item: usize) -> Option<ItemPath> {
        match &self.place {
            Place::Folder(folder) => self.rows.items.get(item).map(|item| folder.join(&item.name)),
            Place::RecycleBin => self.rows.bin.get(item).map(|item| item.path.clone()),
            Place::Home | Place::Settings => None,
        }
    }

    fn is_folder(&self, item: usize) -> bool {
        self.rows.items.get(item).is_some_and(|item| item.kind == ItemKind::Folder)
    }

    fn row_of(&self, item: usize) -> Option<usize> {
        self.rows.visible.iter().position(|&other| other == item)
    }

    fn scrolled(&self) -> f32 {
        f32::from(-self.scroll.0.borrow().base_handle.offset().y).max(0.)
    }

    fn scroll_to(&self, down: f32) {
        self.scroll.0.borrow().base_handle.set_offset(point(px(0.), px(-down.max(0.))));
    }

    fn reveal(&self, row: usize) {
        // With the first row, the title above it comes into view too.
        let line = if row == 0 { 0 } else { self.line_of(row) };
        self.scroll.scroll_to_item(line, ScrollStrategy::Nearest);
    }

    fn reveal_focused(&self) {
        if let Some(row) = self.selection.focused_row(&self.rows.visible) {
            self.reveal(row);
        }
    }
}

impl Focusable for FolderView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for FolderView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .text_size(px(13.5))
            .children(self.filter.as_ref().map(|bar| self.filter_bar(bar, cx)))
            .children(self.icons.is_none().then(|| self.header(cx)))
            .child(self.list(cx))
            .children(self.not_watched.then(|| draw::states::note(crate::ui::text::t("files.not_watched"), cx)))
            .children(self.drop_label(cx))
            .children(self.drop_menu())
            .on_key_down(cx.listener(Self::key_down))
    }
}

/// How the folder is drawn.
#[derive(Clone, Copy, Debug)]
pub struct ShownAs {
    pub icons: bool,
    pub order: SortOrder,
    pub is_grouped: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FolderFacts {
    pub shown: usize,
    pub filtered_out: usize,
    pub selected: usize,
    /// Bytes of the selected files. Folders are not counted.
    pub selected_size: u64,
    /// The active filter hides something.
    pub is_filtered: bool,
    pub is_loading: bool,
}
