//! Keeps two folders the same. Every change is in sight before anything happens.

use std::ops::Range;

use backend_core::{
    items::ItemPath,
    operations::{
        compare::Side,
        sync::{Action, Asks, Change, Way, choose, sum},
    },
};
use backend_engine::{
    operations::Task as Work,
    sync::{Plan, Planning},
};
use gpui::{
    AnyElement, App, Context, FocusHandle, Focusable, FontWeight, IntoElement, KeyDownEvent, Render, Task, Window, div,
    prelude::*, px,
};
use gpui_component::Disableable;

use super::{
    compare::about,
    page::{self, foot, head, message, progress, reason},
    rows::Rows,
};
use crate::{
    app::{Backend, Command, FileWork, Run},
    files::file_icon,
    ui::{
        controls::{choice, component_icon, icon_button, text_button},
        icons,
        text::{number, size, t, t_with},
        theme::colors,
    },
};

enum State {
    Looking(u64),
    Ready,
    Running,
    /// This side is empty and was not before.
    Empty(Side),
    Failed(&'static str),
}

pub struct SyncView {
    run: Run,
    folders: [ItemPath; 2],
    way: Way,
    state: State,
    plan: Option<Plan>,
    rows: Rows,
    /// Dropping it stops the look.
    _work: Task<()>,
}

impl SyncView {
    pub fn new(folders: [ItemPath; 2], run: Run, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            run,
            folders,
            way: Way::default(),
            state: State::Looking(0),
            plan: None,
            rows: Rows::new(cx),
            _work: Task::ready(()),
        };
        this.look(cx);
        this
    }

    /// Finds out what must happen. Nothing is changed.
    pub fn look(&mut self, cx: &mut Context<Self>) {
        self.state = State::Looking(0);
        self.plan = None;
        cx.notify();
        let [left, right] = self.folders.clone();
        let Ok(look) = Backend::engine(cx).sync.plan(left, right, self.way) else {
            self.state = State::Failed("no_thread");
            return;
        };
        self._work = cx.spawn(async move |this, cx| {
            while let Some(news) = look.next().await {
                if this.update(cx, |this, cx| this.heard(news, cx)).is_err() {
                    return;
                }
            }
            // The view may be gone by now.
            let _ = this.update(cx, |this, cx| {
                if matches!(this.state, State::Looking(_)) {
                    this.state = State::Failed("stopped");
                    cx.notify();
                }
            });
        });
    }

    fn heard(&mut self, news: Planning, cx: &mut Context<Self>) {
        self.state = match news {
            Planning::Looking(items) => State::Looking(items),
            Planning::Ready(plan) => {
                self.rows.settle(plan.changes.len(), |_| true);
                self.plan = Some(plan);
                State::Ready
            }
            Planning::Stopped(side) => State::Empty(side),
            Planning::Failed { code, .. } => State::Failed(code),
        };
        cx.notify();
    }

    /// F5. While it runs, a plan would be about files that change.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.state, State::Running) {
            self.look(cx);
        }
    }

    /// The empty side is right so. What was known about these folders is forgotten, so nothing is deleted.
    fn begin_anew(&mut self, cx: &mut Context<Self>) {
        let [left, right] = self.folders.clone();
        self.state = State::Looking(0);
        cx.notify();
        let forget = Backend::engine(cx).sync.begin_anew(left, right);
        self._work = cx.spawn(async move |this, cx| {
            let done = match forget {
                Ok(forget) => forget.next().await.unwrap_or(Err("stopped")),
                Err(_) => Err("no_thread"),
            };
            // The view may be gone by now.
            let _ = this.update(cx, |this, cx| match done {
                Ok(()) => {
                    // Making the right side like an empty left one would delete everything there.
                    this.way = Way::Both;
                    this.look(cx);
                }
                Err(code) => {
                    this.state = State::Failed(code);
                    cx.notify();
                }
            });
        });
    }

    /// After any change of files the plan may be wrong, so it is made anew.
    pub fn work_ended(&mut self, task: &Work, cx: &mut Context<Self>) {
        let is_ours = matches!(task, Work::Sync { folders, .. }
            if [&folders.left.0, &folders.right.0] == [&self.folders[0], &self.folders[1]]);
        if is_ours || !matches!(self.state, State::Looking(_) | State::Running) {
            self.look(cx);
        }
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(plan) = self.plan.take() {
            self.state = State::Running;
            cx.notify();
            let work = FileWork::Sync { folders: plan.folders, changes: plan.changes };
            (self.run)(Command::Work(work), window, cx);
        }
    }

    fn choose(&mut self, at: usize, side: Option<Side>, cx: &mut Context<Self>) {
        self.rows.at = at;
        if let Some(plan) = &mut self.plan {
            choose(&mut plan.changes, at, side);
        }
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.plan.as_ref().map_or(0, |plan| plan.changes.len());
        if !self.rows.focus.is_focused(window) || count == 0 || event.keystroke.modifiers.modified() {
            return;
        }
        let at = self.rows.at;
        match event.keystroke.key.as_str() {
            _ if self.rows.key(event, count, |_| true) => cx.notify(),
            // The arrow points to the side that is changed.
            "right" => self.choose(at, Some(Side::Left), cx),
            "left" => self.choose(at, Some(Side::Right), cx),
            "space" => self.choose(at, None, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn draw_lines(&mut self, lines: Range<usize>, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(plan) = &self.plan else { return Vec::new() };
        lines.filter_map(|at| Some(self.line(at, plan.changes.get(at)?, window, cx))).collect()
    }

    fn line(&self, at: usize, change: &Change, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = colors(cx);
        let name = change.path.to_string_lossy().into_owned();
        let what = t(action(change.action));
        let is_folder =
            change.left.or(change.right).is_some_and(|stamp| stamp.kind == backend_core::items::ItemKind::Folder);
        let picture =
            if is_folder { icons::folder(px(24.), cx).into_any_element() } else { file_icon(&change.path, 24., cx) };
        let [left, right] = [change.left, change.right].map(|stamp| about(stamp, cx));
        let follows = change.follows();
        let button = |id: &'static str,
                      sign: &'static str,
                      label: &'static str,
                      side: Option<Side>,
                      is_on: bool,
                      cx: &mut Context<Self>| {
            icon_button((id, at), sign, t(label))
                .debug_selector(move || format!("{id}-{at}"))
                .size(px(32.))
                .when(is_on, |button| button.bg(colors.selected))
                // The keys do the same, so Tab goes past them.
                .tab_stop(false)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.rows.focus.focus(window, cx);
                    this.choose(at, side, cx);
                }))
        };
        let buttons = [
            button("tool-left", "back", "tools.sync.to_left", Some(Side::Right), follows == Some(Side::Right), cx),
            button("tool-leave", "skip", "tools.sync.leave", None, change.action == Action::Leave, cx),
            button("tool-right", "forward", "tools.sync.to_right", Some(Side::Left), follows == Some(Side::Left), cx),
        ];
        let is_strong = matches!(change.action, Action::Ask(_));
        self.rows
            .line(at, format!("{name}, {what}, {left}, {right}"), false, window, cx)
            .child(picture)
            .child(div().flex_1().min_w_0().truncate().child(name))
            .child(div().w(px(140.)).flex_none().truncate().text_right().text_color(colors.muted).child(left))
            .child(div().flex_none().flex().children(buttons))
            .child(div().w(px(140.)).flex_none().truncate().text_color(colors.muted).child(right))
            .child(
                div()
                    .w(px(170.))
                    .flex_none()
                    .truncate()
                    .font_weight(FontWeight(if is_strong { 640. } else { 500. }))
                    .when(is_strong, |text| text.text_color(colors.accent_text))
                    .child(what),
            )
            .into_any_element()
    }

    fn body(&self, cx: &mut Context<Self>) -> AnyElement {
        let again = || {
            text_button("tool-again", t("tools.look_again"), false, cx)
                .icon(component_icon("refresh"))
                .on_click(cx.listener(|this, _, _, cx| this.look(cx)))
        };
        match &self.state {
            State::Looking(items) => {
                let stop = text_button("tool-stop", t("tools.stop"), false, cx)
                    .debug_selector(|| "tool-stop".into())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this._work = Task::ready(());
                        this.state = State::Failed("stopped");
                        cx.notify();
                    }));
                progress(t_with("tools.duplicates.looking_at", number(*items as usize)), None, stop, cx)
                    .into_any_element()
            }
            // The panel of file work shows how far it is, and stops it.
            State::Running => message("refresh", t("tools.sync.running"), Vec::new(), cx).into_any_element(),
            State::Failed(code) => message("link-off", t(reason(code)), vec![again()], cx).into_any_element(),
            State::Empty(side) => {
                let says = match side {
                    Side::Left => "tools.sync.left_empty",
                    Side::Right => "tools.sync.right_empty",
                };
                let anew = text_button("tool-anew", t("tools.sync.anew"), false, cx)
                    .debug_selector(|| "tool-anew".into())
                    .on_click(cx.listener(|this, _, _, cx| this.begin_anew(cx)));
                message("unplugged", t(says), vec![again(), anew], cx).into_any_element()
            }
            State::Ready => match &self.plan {
                Some(plan) if !plan.changes.is_empty() => {
                    let list = self.rows.list(t("tools.sync"), plan.changes.len(), Self::draw_lines, cx);
                    list.px(px(page::SIDE - 14.)).into_any_element()
                }
                _ => message("check", t("tools.sync.same"), vec![again()], cx).into_any_element(),
            },
        }
    }

    /// What would happen, in words.
    fn sum(&self, plan: &Plan, cx: &mut Context<Self>) -> AnyElement {
        let sum = sum(&plan.changes);
        let parts = [
            (sum.copied, "tools.sync.copied"),
            (sum.replaced, "tools.sync.replaced"),
            (sum.deleted, "tools.sync.deleted"),
            (sum.asked, "tools.sync.asked"),
            (plan.left_out as usize, "tools.compare.left_out"),
        ];
        let mut says: Vec<String> = parts
            .into_iter()
            .filter(|(count, _)| *count > 0)
            .map(|(count, text)| t_with(text, number(count)))
            .collect();
        if sum.bytes > 0 {
            says.insert(1.min(says.len()), t_with("tools.sync.bytes", size(sum.bytes)));
        }
        let has_work = sum.copied + sum.replaced + sum.deleted > 0;
        let start = text_button("tool-run", t("tools.sync.start"), true, cx)
            .debug_selector(|| "tool-run".into())
            .disabled(!has_work)
            .on_click(cx.listener(|this, _, window, cx| this.start(window, cx)));
        foot(says.join(" "), vec![start]).into_any_element()
    }
}

fn action(action: Action) -> &'static str {
    match action {
        Action::Copy(Side::Left) => "tools.sync.copy_left",
        Action::Copy(Side::Right) => "tools.sync.copy_right",
        Action::Replace(Side::Left) => "tools.sync.replace_left",
        Action::Replace(Side::Right) => "tools.sync.replace_right",
        Action::Delete(Side::Left) => "tools.sync.delete_left",
        Action::Delete(Side::Right) => "tools.sync.delete_right",
        Action::Ask(Asks::BothChanged) => "tools.sync.both_changed",
        Action::Ask(Asks::DeletedOn(Side::Left)) => "tools.sync.gone_left",
        Action::Ask(Asks::DeletedOn(Side::Right)) => "tools.sync.gone_right",
        Action::Ask(Asks::TargetNewer) => "tools.sync.target_newer",
        Action::Leave => "tools.sync.left_alone",
    }
}

impl Focusable for SyncView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.rows.focus.clone()
    }
}

impl Render for SyncView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let change = move |way, _: &mut Window, cx: &mut App| {
            view.update(cx, |this, cx| {
                // While it runs, another plan would be about files that change.
                if !matches!(this.state, State::Running) {
                    this.way = way;
                    this.look(cx);
                }
            });
        };
        let ways = [(Way::ToRight, "tools.sync.one_way"), (Way::Both, "tools.sync.both_ways")];
        let buttons = vec![
            choice("tools.sync.way", self.way, ways, change, cx).into_any_element(),
            icon_button("tool-refresh", "refresh", t("tools.look_again"))
                .on_click(cx.listener(|this, _, _, cx| this.refresh(cx)))
                .into_any_element(),
        ];
        let plan = self.plan.as_ref().filter(|plan| matches!(self.state, State::Ready) && !plan.changes.is_empty());
        let has_list = plan.is_some();
        let sum = plan.map(|plan| self.sum(plan, cx));
        div()
            .size_full()
            .flex()
            .flex_col()
            .text_color(colors(cx).text)
            .on_key_down(cx.listener(Self::key))
            // Without the list the page itself has the keyboard, so that every shortcut still works.
            .when(!has_list, |page| page.track_focus(&self.rows.focus))
            .child(head(t("tools.sync"), page::both(&self.folders), buttons, cx))
            .child(self.body(cx))
            .children(sum)
    }
}
