//! Keeps two folders the same. Every change is in sight before anything happens.

use backend_core::{
    items::ItemPath,
    operations::{
        compare::Side,
        sync::{Action, Sum, Way, choose, sum},
    },
};
use backend_engine::{
    operations::Task as Work,
    sync::{KEPT, Plan, Planning},
};
use gpui::{App, Context, KeyDownEvent, Task, Window};

use super::rows::Rows;
use crate::{
    app::{Backend, Command, FileWork, Run},
    transfers::ask_sync_delete,
    window,
};

pub(super) enum State {
    Looking(u64),
    Ready,
    Running,
    /// This side is empty and was not before.
    Empty(Side),
    Failed(&'static str),
}

pub struct SyncView {
    pub(super) run: Run,
    /// Without a split view. The pane says it when it draws the page.
    pub(super) is_alone: bool,
    pub(super) folders: [ItemPath; 2],
    pub(super) way: Way,
    pub(super) state: State,
    pub(super) plan: Option<Plan>,
    /// How much the plan does.
    pub(super) sum: Sum,
    pub(super) rows: Rows,
    /// Dropping it stops the look.
    pub(super) _work: Task<()>,
}

impl SyncView {
    pub fn new(folders: [ItemPath; 2], run: Run, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            run,
            is_alone: true,
            folders,
            way: Way::default(),
            state: State::Looking(0),
            plan: None,
            sum: Sum::default(),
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

    pub(super) fn heard(&mut self, news: Planning, cx: &mut Context<Self>) {
        self.state = match news {
            Planning::Looking(items) => State::Looking(items),
            Planning::Ready(plan) => {
                self.rows.settle(plan.changes.len(), |_| true);
                self.sum = sum(&plan.changes);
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
    pub(super) fn begin_anew(&mut self, cx: &mut Context<Self>) {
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

    /// Asks first when something is deleted.
    pub(super) fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(plan) = &self.plan else { return };
        let mut deleted = plan.changes.iter().filter_map(|change| match change.action {
            Action::Delete(side) => Some((side, &change.path)),
            _ => None,
        });
        let Some((_, example)) = deleted.clone().next() else { return self.run_plan(window, cx) };
        let kept = deleted.any(|(side, _)| !plan.has_bin[side as usize]).then_some(KEPT);
        let (this, asked) = (cx.weak_entity(), plan.clone());
        let yes = move |window: &mut Window, cx: &mut App| {
            // The view may be gone, and the yes was for this plan only.
            let _ = this.update(cx, |this, cx| {
                if this.plan.as_ref() == Some(&asked) {
                    this.run_plan(window, cx);
                } else {
                    // Later, because the message needs this window.
                    cx.defer(|cx| window::tell("tools.sync.changed", cx));
                }
            });
        };
        ask_sync_delete(example.clone(), self.sum.deleted, kept, yes, window, cx);
    }

    fn run_plan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(plan) = self.plan.take() {
            self.state = State::Running;
            cx.notify();
            let work = FileWork::Sync { folders: plan.folders, changes: plan.changes };
            (self.run)(Command::Work(work), window, cx);
        }
    }

    pub(super) fn choose(&mut self, at: usize, side: Option<Side>, cx: &mut Context<Self>) {
        self.rows.at = at;
        if let Some(plan) = &mut self.plan {
            choose(&mut plan.changes, at, side);
            self.sum = sum(&plan.changes);
        }
        cx.notify();
    }

    pub(super) fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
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
}
