//! Two folders beside each other. What differs can be copied across.

use std::{collections::HashSet, ops::Range, time::SystemTime};

use backend_core::{
    items::{ItemKind, ItemPath},
    navigation::{Place, Tool},
    operations::{
        Stamp,
        compare::{By, Difference, Pair, Side},
    },
};
use backend_engine::{
    compare::{Compared, Comparing},
    operations::Task as Work,
};
use gpui::{
    AnyElement, App, Context, FocusHandle, Focusable, IntoElement, KeyDownEvent, Render, Task, Window, div, prelude::*,
    px,
};
use gpui_component::Disableable;

use super::{
    page::{self, foot, head, message, progress, reason},
    rows::Rows,
};
use crate::{
    app::{Backend, Command, FileWork, Run},
    files::file_icon,
    home::words::when,
    ui::{
        controls::{choice, component_icon, icon_button, text_button},
        icons::{self, icon},
        text::{number, size, t, t_with},
        theme::colors,
    },
};

enum State {
    Working(Option<Comparing>),
    Ready { left_out: u64 },
    Failed(&'static str),
}

pub struct CompareView {
    run: Run,
    folders: [ItemPath; 2],
    by: By,
    shows_same: bool,
    state: State,
    pairs: Vec<Pair>,
    /// The pairs in the list, by their number in `pairs`.
    shown: Vec<usize>,
    /// Chosen to be copied, by the same number.
    chosen: HashSet<usize>,
    rows: Rows,
    /// Dropping it stops the work.
    _work: Task<()>,
}

impl CompareView {
    pub fn new(folders: [ItemPath; 2], run: Run, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            run,
            folders,
            by: By::default(),
            shows_same: false,
            state: State::Working(None),
            pairs: Vec::new(),
            shown: Vec::new(),
            chosen: HashSet::new(),
            rows: Rows::new(cx),
            _work: Task::ready(()),
        };
        this.look(cx);
        this
    }

    /// Compares from the start.
    pub fn look(&mut self, cx: &mut Context<Self>) {
        self.state = State::Working(None);
        self.set_pairs(Vec::new());
        cx.notify();
        let [left, right] = self.folders.clone();
        let Ok(compare) = Backend::engine(cx).compare.folders(left, right, self.by) else {
            self.state = State::Failed("no_thread");
            return;
        };
        self._work = cx.spawn(async move |this, cx| {
            while let Some(news) = compare.next().await {
                if this.update(cx, |this, cx| this.heard(news, cx)).is_err() {
                    return;
                }
            }
            // The view may be gone by now.
            let _ = this.update(cx, |this, cx| {
                if matches!(this.state, State::Working(_)) {
                    this.state = State::Failed("stopped");
                    cx.notify();
                }
            });
        });
    }

    fn heard(&mut self, news: Comparing, cx: &mut Context<Self>) {
        self.state = match news {
            Comparing::Done(Compared { pairs, left_out }) => {
                self.set_pairs(pairs);
                State::Ready { left_out }
            }
            Comparing::Failed { code, .. } => State::Failed(code),
            going => State::Working(Some(going)),
        };
        cx.notify();
    }

    fn set_pairs(&mut self, pairs: Vec<Pair>) {
        self.pairs = pairs;
        self.chosen.clear();
        self.show();
    }

    fn show(&mut self) {
        let is_shown = |pair: &Pair| self.shows_same || pair.difference != Difference::Same;
        self.shown = (0..self.pairs.len()).filter(|at| is_shown(&self.pairs[*at])).collect();
        self.rows.settle(self.shown.len(), |_| true);
    }

    /// Copied files are the same now, and undone ones are not.
    pub fn work_ended(&mut self, task: &Work, cx: &mut Context<Self>) {
        let changes_files = !matches!(task, Work::EmptyRecycleBin(_));
        if changes_files && !matches!(self.state, State::Working(_)) {
            self.look(cx);
        }
    }

    fn toggle(&mut self, at: usize, cx: &mut Context<Self>) {
        self.rows.at = at;
        if let Some(pair) = self.shown.get(at).filter(|pair| self.pairs[**pair].difference != Difference::Same)
            && !self.chosen.remove(pair)
        {
            self.chosen.insert(*pair);
        }
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.rows.focus.is_focused(window) {
            return;
        }
        let keys = event.keystroke.modifiers;
        if !self.rows.key(event, self.shown.len(), |_| true) {
            match event.keystroke.key.as_str() {
                "a" if keys.control => {
                    let differs = |at: &usize| self.pairs[*at].difference != Difference::Same;
                    self.chosen = self.shown.iter().copied().filter(differs).collect();
                }
                "escape" => self.chosen.clear(),
                "space" => self.toggle(self.rows.at, cx),
                "enter" => self.open(self.rows.at, window, cx),
                _ => return,
            }
        }
        cx.notify();
        cx.stop_propagation();
    }

    /// Two files are shown side by side, and two folders too. Anything else is shown where it is.
    fn open(&self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pair) = self.shown.get(at).map(|pair| &self.pairs[*pair]) else { return };
        let [left, right] = [Side::Left, Side::Right].map(|side| self.path(pair, side));
        let command = match (pair.left.map(|stamp| stamp.kind), pair.right.map(|stamp| stamp.kind)) {
            (Some(ItemKind::File), Some(ItemKind::File)) => Command::Go(Place::Tool(Tool::Files(left, right))),
            (Some(ItemKind::Folder), Some(ItemKind::Folder)) => Command::Go(Place::Tool(Tool::Compare(left, right))),
            (Some(_), _) => Command::Reveal(left),
            (None, _) => Command::Reveal(right),
        };
        (self.run)(command, window, cx);
    }

    fn path(&self, pair: &Pair, side: Side) -> ItemPath {
        self.folders[side as usize].join(&pair.path)
    }

    /// What Copy would bring to this side.
    fn to_copy(&self, to: Side) -> Vec<(ItemPath, ItemPath)> {
        let mut chosen: Vec<usize> = self.chosen.iter().copied().collect();
        chosen.sort_unstable();
        let pairs = chosen.into_iter().map(|at| &self.pairs[at]).filter(|pair| pair.on(to.other()).is_some());
        pairs.map(|pair| (self.path(pair, to.other()), self.path(pair, to))).collect()
    }

    fn draw_lines(&mut self, lines: Range<usize>, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        lines.filter_map(|at| Some(self.line(at, *self.shown.get(at)?, window, cx))).collect()
    }

    fn line(&self, at: usize, number: usize, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let (pair, colors) = (&self.pairs[number], colors(cx));
        let is_chosen = self.chosen.contains(&number);
        let says = t(difference(pair.difference));
        let name = pair.path.to_string_lossy().into_owned();
        let picture = if pair.has_folder() {
            icons::folder(px(24.), cx).into_any_element()
        } else {
            file_icon(&pair.path, 24., cx)
        };
        let [left, right] = [pair.left, pair.right].map(|stamp| about(stamp, cx));
        self.rows
            .line(at, format!("{name}, {says}, {left}, {right}"), is_chosen, window, cx)
            .cursor_pointer()
            .when(is_chosen, |line| line.bg(colors.selected))
            .child(picture)
            .child(div().flex_1().min_w_0().truncate().child(name))
            .child(div().w(px(150.)).flex_none().truncate().text_right().text_color(colors.muted).child(left))
            .child(
                div()
                    .w(px(110.))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_center()
                    .text_size(px(12.))
                    .child(icon(sign(pair.difference), px(18.)).text_color(colors.accent_text))
                    .child(says),
            )
            .child(div().w(px(150.)).flex_none().truncate().text_color(colors.muted).child(right))
            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                this.rows.focus.focus(window, cx);
                if event.click_count() == 2 {
                    this.open(at, window, cx);
                } else {
                    this.toggle(at, cx);
                }
            }))
            .into_any_element()
    }

    fn body(&self, cx: &mut Context<Self>) -> AnyElement {
        let again = || {
            text_button("tool-again", t("tools.look_again"), false, cx)
                .debug_selector(|| "tool-again".into())
                .icon(component_icon("refresh"))
                .on_click(cx.listener(|this, _, _, cx| this.look(cx)))
        };
        match &self.state {
            State::Working(news) => {
                let stop = text_button("tool-stop", t("tools.stop"), false, cx)
                    .debug_selector(|| "tool-stop".into())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this._work = Task::ready(());
                        this.state = State::Failed("stopped");
                        cx.notify();
                    }));
                let (says, part) = match news {
                    Some(Comparing::Reading { done, total }) => {
                        let part = *done as f64 / (*total).max(1) as f64;
                        (
                            t_with("tools.duplicates.comparing", size(*done)).replacen("{}", &size(*total), 1),
                            Some(part as f32),
                        )
                    }
                    Some(Comparing::Looking(items)) => {
                        (t_with("tools.duplicates.looking_at", number(*items as usize)), None)
                    }
                    _ => (t("tools.duplicates.looking").into(), None),
                };
                progress(says, part, stop, cx).into_any_element()
            }
            State::Failed(code) => message("link-off", t(reason(code)), vec![again()], cx).into_any_element(),
            State::Ready { .. } if self.shown.is_empty() => {
                message("check", t("tools.compare.same"), vec![again()], cx).into_any_element()
            }
            State::Ready { .. } => {
                let list = self.rows.list(t("tools.compare"), self.shown.len(), Self::draw_lines, cx);
                list.px(px(page::SIDE - 14.)).into_any_element()
            }
        }
    }

    fn sum(&self, left_out: u64, cx: &mut Context<Self>) -> AnyElement {
        let differs = self.pairs.iter().filter(|pair| pair.difference != Difference::Same).count();
        let mut says = match self.chosen.len() {
            0 => t_with("tools.compare.differences", number(differs)),
            chosen => t_with("tools.compare.chosen", number(chosen)),
        };
        if left_out > 0 {
            says = format!("{says} {}", t_with("tools.compare.left_out", number(left_out as usize)));
        }
        let button = |to: Side, id: &'static str, label: &'static str, sign: &'static str, cx: &mut Context<Self>| {
            let is_empty = self.to_copy(to).is_empty();
            text_button(id, t(label), false, cx)
                .icon(component_icon(sign))
                .debug_selector(move || id.into())
                .disabled(is_empty)
                .on_click(cx.listener(move |this, _, window, cx| {
                    (this.run)(Command::Work(FileWork::CopyPairs(this.to_copy(to))), window, cx);
                }))
        };
        let left = button(Side::Left, "tool-to-left", "tools.compare.to_left", "back", cx);
        let right = button(Side::Right, "tool-to-right", "tools.compare.to_right", "forward", cx);
        foot(says, vec![left, right]).into_any_element()
    }
}

/// How a file looks on one side, in a few words.
pub fn about(stamp: Option<Stamp>, cx: &App) -> String {
    match stamp {
        None => t("tools.compare.nothing").into(),
        Some(stamp) if stamp.kind == ItemKind::Folder => t("tools.compare.folder").into(),
        Some(stamp) => {
            let changed = when(stamp.modified, SystemTime::now(), Backend::engine(cx).files.clock_offset());
            format!("{}, {changed}", size(stamp.size))
        }
    }
}

fn difference(difference: Difference) -> &'static str {
    match difference {
        Difference::Same => "tools.compare.is_same",
        Difference::Only(Side::Left) => "tools.compare.only_left",
        Difference::Only(Side::Right) => "tools.compare.only_right",
        Difference::Newer(Side::Left) => "tools.compare.newer_left",
        Difference::Newer(Side::Right) => "tools.compare.newer_right",
        Difference::Different => "tools.compare.different",
        Difference::Unknown => "tools.compare.unknown",
    }
}

fn sign(difference: Difference) -> &'static str {
    match difference {
        Difference::Same => "check",
        Difference::Only(Side::Left) | Difference::Newer(Side::Left) => "forward",
        Difference::Only(Side::Right) | Difference::Newer(Side::Right) => "back",
        Difference::Different => "replace",
        Difference::Unknown => "help",
    }
}

impl Focusable for CompareView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.rows.focus.clone()
    }
}

impl Render for CompareView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (view, other) = (cx.entity(), cx.entity());
        let by = [
            (By::Name, "tools.by.name"),
            (By::Size, "tools.by.size"),
            (By::Date, "tools.by.date"),
            (By::Content, "tools.by.content"),
        ];
        let change = move |by, _: &mut Window, cx: &mut App| {
            view.update(cx, |this, cx| {
                this.by = by;
                this.look(cx);
            });
        };
        let show = move |all, _: &mut Window, cx: &mut App| {
            other.update(cx, |this, cx| {
                this.shows_same = all;
                this.chosen.clear();
                this.show();
                cx.notify();
            });
        };
        let which = [(false, "tools.show.differences"), (true, "tools.show.all")];
        let buttons = vec![
            choice("tools.by", self.by, by, change, cx).into_any_element(),
            choice("tools.show", self.shows_same, which, show, cx).into_any_element(),
            icon_button("tool-refresh", "refresh", t("tools.look_again"))
                .on_click(cx.listener(|this, _, _, cx| this.look(cx)))
                .into_any_element(),
        ];
        let has_list = matches!(self.state, State::Ready { .. }) && !self.shown.is_empty();
        let sum = match self.state {
            State::Ready { left_out } if !self.shown.is_empty() => Some(self.sum(left_out, cx)),
            _ => None,
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .text_color(colors(cx).text)
            .on_key_down(cx.listener(Self::key))
            // Without the list the page itself has the keyboard, so that every shortcut still works.
            .when(!has_list, |page| page.track_focus(&self.rows.focus))
            .child(head(t("tools.compare"), page::both(&self.folders), buttons, cx))
            .child(self.body(cx))
            .children(sum)
    }
}
