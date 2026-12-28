//! Two folders beside each other. What differs can be copied across.

use std::collections::HashSet;

use backend_core::{
    items::{ItemKind, ItemPath},
    navigation::{Place, Tool},
    operations::compare::{By, Difference, Pair, Side},
};
use backend_engine::{
    compare::{Compared, Comparing},
    operations::Task as Work,
};
use gpui::{Context, KeyDownEvent, Task, Window};

use super::rows::Rows;
use crate::app::{Backend, Command, Run};

pub(super) enum State {
    Working(Option<Comparing>),
    Ready { left_out: u64 },
    Failed(&'static str),
}

pub struct CompareView {
    pub(super) run: Run,
    /// Without a split view. The pane says it when it draws the page.
    pub(super) is_alone: bool,
    pub(super) folders: [ItemPath; 2],
    pub(super) by: By,
    pub(super) shows_same: bool,
    pub(super) state: State,
    pub(super) pairs: Vec<Pair>,
    /// How many of them are not the same.
    pub(super) differs: usize,
    /// The pairs in the list, by their number in `pairs`.
    pub(super) shown: Vec<usize>,
    /// Chosen to be copied, by the same number.
    pub(super) chosen: HashSet<usize>,
    pub(super) rows: Rows,
    /// Dropping it stops the work.
    pub(super) _work: Task<()>,
}

impl CompareView {
    pub fn new(folders: [ItemPath; 2], run: Run, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            run,
            is_alone: true,
            folders,
            by: By::default(),
            shows_same: false,
            state: State::Working(None),
            pairs: Vec::new(),
            differs: 0,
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

    pub(super) fn heard(&mut self, news: Comparing, cx: &mut Context<Self>) {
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

    pub(super) fn set_pairs(&mut self, pairs: Vec<Pair>) {
        self.differs = pairs.iter().filter(|pair| pair.difference != Difference::Same).count();
        self.pairs = pairs;
        self.chosen.clear();
        self.show();
    }

    pub(super) fn show(&mut self) {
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

    pub(super) fn toggle(&mut self, at: usize, cx: &mut Context<Self>) {
        self.rows.at = at;
        if let Some(pair) = self.shown.get(at).filter(|pair| self.pairs[**pair].difference != Difference::Same)
            && !self.chosen.remove(pair)
        {
            self.chosen.insert(*pair);
        }
        cx.notify();
    }

    pub(super) fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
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
    pub(super) fn open(&self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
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

    pub(super) fn path(&self, pair: &Pair, side: Side) -> ItemPath {
        self.folders[side as usize].join(&pair.path)
    }

    pub(super) fn can_copy(&self, to: Side) -> bool {
        self.chosen.iter().any(|at| self.pairs[*at].on(to.other()).is_some())
    }

    /// What Copy would bring to this side.
    pub(super) fn to_copy(&self, to: Side) -> Vec<(ItemPath, ItemPath)> {
        let mut chosen: Vec<usize> = self.chosen.iter().copied().collect();
        chosen.sort_unstable();
        let pairs = chosen.into_iter().map(|at| &self.pairs[at]).filter(|pair| pair.on(to.other()).is_some());
        pairs.map(|pair| (self.path(pair, to.other()), self.path(pair, to))).collect()
    }
}
