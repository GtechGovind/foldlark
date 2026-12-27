//! Finds files with the same content, and lets all but one of each go.

use std::{ops::Range, time::SystemTime};

use backend_core::{
    items::ItemPath,
    operations::duplicates::{Copies, Keep},
};
use backend_engine::{
    duplicates::{Finding, LeftOut},
    operations::Task as Work,
};
use gpui::{
    AnyElement, Context, FocusHandle, Focusable, FontWeight, IntoElement, KeyDownEvent, Render, SharedString, Task,
    Window, div, prelude::*, px,
};
use gpui_component::Disableable;

use super::{
    count,
    page::{self, foot, head, message, progress},
    rows::{LINE, Rows},
};
use crate::{
    app::{Backend, Command, FileWork, Run},
    files::file_icon,
    home::words::{name, place, when},
    ui::{
        controls::{choice, component_icon, icon_button, text_button},
        icons::icon,
        text::{number, size, t, t_with},
        theme::colors,
    },
};

enum State {
    Looking(Option<Finding>),
    Ready(LeftOut),
    Stopped,
}

/// A line of the list, by the number of its group and of its file in there.
#[derive(Clone, Copy)]
enum Line {
    Title(usize),
    File(usize, usize),
}

pub struct DuplicatesView {
    run: Run,
    folder: ItemPath,
    state: State,
    copies: Vec<Copies>,
    lines: Vec<Line>,
    keep: Keep,
    rows: Rows,
    /// Dropping it stops the search.
    _work: Task<()>,
}

impl DuplicatesView {
    pub fn new(folder: ItemPath, run: Run, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            run,
            folder,
            state: State::Stopped,
            copies: Vec::new(),
            lines: Vec::new(),
            keep: Keep::All,
            rows: Rows::new(cx),
            _work: Task::ready(()),
        };
        this.look(cx);
        this
    }

    /// Searches from the start.
    pub fn look(&mut self, cx: &mut Context<Self>) {
        self.state = State::Looking(None);
        self.set_copies(Vec::new());
        cx.notify();
        let Ok(search) = Backend::engine(cx).duplicates.find(self.folder.clone()) else {
            self.state = State::Stopped;
            return;
        };
        self._work = cx.spawn(async move |this, cx| {
            while let Some(finding) = search.next().await {
                let heard = this.update(cx, |this, cx| this.heard(finding, cx));
                if heard.is_err() {
                    return;
                }
            }
            // The view may be gone by now.
            let _ = this.update(cx, |this, cx| {
                if matches!(this.state, State::Looking(_)) {
                    this.state = State::Stopped;
                    cx.notify();
                }
            });
        });
    }

    fn heard(&mut self, finding: Finding, cx: &mut Context<Self>) {
        self.state = match finding {
            Finding::Found { mut copies, left_out } => {
                copies.iter_mut().for_each(|copies| copies.choose(self.keep));
                self.set_copies(copies);
                State::Ready(left_out)
            }
            going => State::Looking(Some(going)),
        };
        cx.notify();
    }

    fn set_copies(&mut self, copies: Vec<Copies>) {
        self.copies = copies;
        self.lines.clear();
        for (group, copies) in self.copies.iter().enumerate() {
            self.lines.push(Line::Title(group));
            self.lines.extend((0..copies.files().count()).map(|file| Line::File(group, file)));
        }
        let lines = &self.lines;
        self.rows.settle(lines.len(), |at| matches!(lines[at], Line::File(..)));
    }

    /// Leaves out what is gone after a delete, and looks again after Undo brought something back.
    pub fn work_ended(&mut self, task: &Work, cx: &mut Context<Self>) {
        match task {
            Work::Undo(_) | Work::Redo(_) if !self.copies.is_empty() => self.look(cx),
            Work::Delete { .. } | Work::DeleteCopies { .. } | Work::Move { .. } | Work::Rename { .. }
                if !self.copies.is_empty() =>
            {
                let Ok(left) = Backend::engine(cx).duplicates.still_there(self.copies.clone()) else { return };
                self._work = cx.spawn(async move |this, cx| {
                    if let Some(copies) = left.next().await {
                        // The view may be gone by now.
                        let _ = this.update(cx, |this, cx| {
                            this.set_copies(copies);
                            cx.notify();
                        });
                    }
                });
            }
            _ => {}
        }
    }

    fn choose(&mut self, keep: Keep, cx: &mut Context<Self>) {
        self.keep = keep;
        self.copies.iter_mut().for_each(|copies| copies.choose(keep));
        cx.notify();
    }

    fn toggle(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.rows.at = at;
        cx.notify();
        let Some(Line::File(group, file)) = self.lines.get(at).copied() else { return };
        let Some(goes) = self.copies[group].files().nth(file).map(|(_, goes)| goes) else { return };
        if !self.copies[group].set(file, !goes) {
            (self.run)(Command::Tell("tools.duplicates.one_stays"), window, cx);
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.rows.focus.is_focused(window) {
            return;
        }
        let lines = &self.lines;
        if self.rows.key(event, lines.len(), |at| matches!(lines[at], Line::File(..))) {
            cx.notify();
        } else {
            match event.keystroke.key.as_str() {
                "space" => self.toggle(self.rows.at, window, cx),
                "enter" => self.show(self.rows.at, window, cx),
                _ => return,
            }
        }
        cx.stop_propagation();
    }

    /// Goes to the file in its folder.
    fn show(&self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Line::File(group, file)) = self.lines.get(at)
            && let Some((file, _)) = self.copies[*group].files().nth(*file)
        {
            (self.run)(Command::Reveal(file.path.clone()), window, cx);
        }
    }

    fn remove(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let copies = self.copies.iter().filter_map(Copies::to_remove).collect();
        (self.run)(Command::Work(FileWork::DeleteCopies(copies)), window, cx);
    }

    fn draw_lines(&mut self, lines: Range<usize>, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let now = SystemTime::now();
        let draw = |at: usize| match *self.lines.get(at)? {
            Line::Title(group) => Some(self.title(group, cx)),
            Line::File(group, file) => self.file(at, group, file, now, window, cx),
        };
        lines.filter_map(draw).collect()
    }

    fn title(&self, group: usize, cx: &Context<Self>) -> AnyElement {
        let copies = &self.copies[group];
        let says =
            t_with("tools.duplicates.group", number(copies.files().count())).replacen("{}", &size(copies.size), 1);
        div()
            .h(LINE)
            .flex()
            .items_end()
            .px(px(14.))
            .pb(px(6.))
            .font_weight(FontWeight(640.))
            .text_color(colors(cx).muted)
            .child(says)
            .into_any_element()
    }

    fn file(
        &self,
        at: usize,
        group: usize,
        file: usize,
        now: SystemTime,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (file, goes) = self.copies.get(group)?.files().nth(file)?;
        let colors = colors(cx);
        let fate = t(if goes { "tools.duplicates.goes" } else { "tools.duplicates.stays" });
        let (title, folder) = (name(&file.path), place(&file.path));
        let changed = when(file.modified, now, Backend::engine(cx).files.clock_offset());
        let line = self
            .rows
            .line(at, format!("{title}, {fate}, {folder}, {changed}"), goes, window, cx)
            .cursor_pointer()
            .child(
                div()
                    .size(px(22.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(7.))
                    .border_2()
                    .border_color(if goes { colors.accent } else { colors.muted })
                    .when(goes, |sign| {
                        sign.bg(colors.accent).child(icon("check", px(16.)).text_color(colors.on_accent))
                    }),
            )
            .child(file_icon(&file.path, 24., cx))
            .child(div().flex_none().max_w(gpui::relative(0.4)).truncate().child(title))
            .child(div().flex_1().min_w_0().truncate().text_color(colors.muted).child(folder))
            .child(div().flex_none().text_color(colors.muted).child(changed))
            .child(div().w(px(56.)).flex_none().text_right().font_weight(FontWeight(600.)).child(fate))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.rows.focus.focus(window, cx);
                this.toggle(at, window, cx);
            }));
        Some(line.into_any_element())
    }

    fn body(&self, cx: &mut Context<Self>) -> AnyElement {
        let again = || text_button("tool-again", t("tools.look_again"), false, cx).icon(component_icon("refresh"));
        match &self.state {
            State::Looking(finding) => {
                let stop = text_button("tool-stop", t("tools.stop"), false, cx)
                    .debug_selector(|| "tool-stop".into())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this._work = Task::ready(());
                        this.state = State::Stopped;
                        cx.notify();
                    }));
                let (says, part) = match finding {
                    Some(Finding::Comparing { done, total }) => {
                        let part = *done as f64 / (*total).max(1) as f64;
                        let says = t_with("tools.duplicates.comparing", size(*done)).replacen("{}", &size(*total), 1);
                        (says, Some(part as f32))
                    }
                    Some(Finding::Looking(files)) => {
                        (t_with("tools.duplicates.looking_at", number(*files as usize)), None)
                    }
                    _ => (t("tools.duplicates.looking").into(), None),
                };
                progress(says, part, stop, cx).into_any_element()
            }
            State::Stopped => {
                let again = again().on_click(cx.listener(|this, _, _, cx| this.look(cx)));
                message("copy", t("tools.stopped"), vec![again], cx).into_any_element()
            }
            State::Ready(left_out) if self.copies.is_empty() => {
                let again = again().on_click(cx.listener(|this, _, _, cx| this.look(cx)));
                message("check", t("tools.duplicates.none"), vec![again], cx)
                    .children(left_out_line(left_out).map(|line| div().text_color(colors(cx).muted).child(line)))
                    .into_any_element()
            }
            State::Ready(_) => {
                let list = self.rows.list(t("tools.duplicates"), self.lines.len(), Self::draw_lines, cx);
                list.px(px(page::SIDE - 14.)).into_any_element()
            }
        }
    }

    fn sum(&self, left_out: &LeftOut, cx: &mut Context<Self>) -> AnyElement {
        let going: usize = self.copies.iter().map(|copies| copies.files().filter(|(_, goes)| *goes).count()).sum();
        let freed: u64 = self.copies.iter().map(Copies::freed).sum();
        let mut says = if going == 0 {
            t_with("tools.duplicates.wasted", size(self.copies.iter().map(Copies::wasted).sum()))
        } else {
            t_with("tools.duplicates.sum", count(going)).replacen("{}", &size(freed), 1)
        };
        if let Some(line) = left_out_line(left_out) {
            says = format!("{says} {line}");
        }
        let remove = text_button("tool-run", t("tools.duplicates.remove"), true, cx)
            .debug_selector(|| "tool-run".into())
            .disabled(going == 0)
            .on_click(cx.listener(|this, _, window, cx| this.remove(window, cx)));
        foot(says, vec![remove]).into_any_element()
    }
}

/// What was not compared, when there is something.
fn left_out_line(left_out: &LeftOut) -> Option<String> {
    let cloud = (left_out.cloud > 0).then(|| t_with("tools.duplicates.cloud", number(left_out.cloud as usize)));
    let unreadable =
        (left_out.unreadable > 0).then(|| t_with("tools.duplicates.unreadable", number(left_out.unreadable as usize)));
    let lines: Vec<String> = [cloud, unreadable].into_iter().flatten().collect();
    (!lines.is_empty()).then(|| lines.join(" "))
}

impl Focusable for DuplicatesView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.rows.focus.clone()
    }
}

impl Render for DuplicatesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let mut buttons = Vec::new();
        if !self.copies.is_empty() {
            let values = [
                (Keep::All, "tools.keep.all"),
                (Keep::Newest, "tools.keep.newest"),
                (Keep::Oldest, "tools.keep.oldest"),
                (Keep::ShortestPath, "tools.keep.shortest"),
            ];
            let change =
                move |keep, _: &mut Window, cx: &mut gpui::App| view.update(cx, |this, cx| this.choose(keep, cx));
            buttons.push(choice("tools.keep", self.keep, values, change, cx).into_any_element());
        }
        buttons.push(
            icon_button("tool-refresh", "refresh", t("tools.look_again"))
                .on_click(cx.listener(|this, _, _, cx| this.look(cx)))
                .into_any_element(),
        );
        let has_list = matches!(self.state, State::Ready(_)) && !self.copies.is_empty();
        let about: SharedString = self.folder.to_string_lossy().into_owned().into();
        let sum = match self.state {
            State::Ready(left_out) if !self.copies.is_empty() => Some(self.sum(&left_out, cx)),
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
            .child(head(t("tools.duplicates"), about, buttons, cx))
            .child(self.body(cx))
            .children(sum)
    }
}
