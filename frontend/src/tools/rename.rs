//! Renames many items at once: steps at the left, and at the right what comes out of them.

use std::sync::Arc;

use backend_core::{
    items::ItemPath,
    operations::rename_rules::{RenameRules, RenameStep},
};
use backend_engine::operations::{NAMES_CLASH, NewNames, NewNamesEvent, RenameList, ToRename};
use gpui::{
    App, Context, Entity, FocusHandle, Focusable, ScrollStrategy, Subscription, Task, UniformListScrollHandle, Window,
};
use gpui_component::{WindowExt, input::InputState};

use super::{
    cover::on_escape,
    rename_step::{KINDS, StepBox},
    rename_text::NamesText,
};
use crate::app::{Backend, Command, FileWork, Run};

pub struct BatchRename {
    pub(super) run: Run,
    pub(super) focus: FocusHandle,
    pub(super) list: RenameList,
    pub(super) steps: Vec<StepBox>,
    next_id: usize,
    pub(super) with_ending: bool,
    /// Used in place of the steps while it is there.
    pub(super) text: Option<NamesText>,
    /// What the steps made of the names, or the last ones while new ones are on their way.
    pub(super) names: Arc<NewNames>,
    pub(super) state: State,
    /// The box for the name of new saved steps.
    pub(super) saving: Option<(Entity<InputState>, Subscription)>,
    pub(super) scroll: UniformListScrollHandle,
    /// The row the keyboard is on.
    pub(super) row: usize,
    working: Task<()>,
    _keys: Subscription,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum State {
    Checking,
    /// So many pictures are read, of so many.
    Reading(usize, usize),
    Ready,
    /// The names are being changed.
    Renaming,
}

impl BatchRename {
    pub fn new(items: Vec<ToRename>, run: Run, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let keys = on_escape(&focus, cx, Self::escape);
        let mut page = Self {
            run,
            focus,
            list: Backend::engine(cx).operations.rename_list(items),
            steps: Vec::new(),
            next_id: 0,
            with_ending: false,
            text: None,
            names: Arc::default(),
            state: State::Checking,
            saving: None,
            scroll: UniformListScrollHandle::new(),
            row: 0,
            working: Task::ready(()),
            _keys: keys,
        };
        page.add(KINDS[0].2(), window, cx);
        page
    }

    /// Goes on where it was left, when it is for the same items. Else it is of no use.
    pub fn open_again(&mut self, items: &[ToRename], cx: &mut Context<Self>) -> bool {
        if !self.list.items().iter().map(|item| &item.path).eq(items.iter().map(|item| &item.path)) {
            return false;
        }
        if self.state != State::Renaming {
            // They may have changed since.
            self.list = Backend::engine(cx).operations.rename_list(items.to_vec());
            self.look_again(cx);
        }
        true
    }

    /// Puts the keyboard into the first text box.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(text) = &self.text {
            return text.input.update(cx, |input, cx| input.focus(window, cx));
        }
        match self.steps.iter().find_map(|step| step.inputs.first()) {
            Some((_, input)) => input.read(cx).focus_handle(cx).focus(window, cx),
            None => self.focus.focus(window, cx),
        }
    }

    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving.take().is_some() || window.has_focused_input(cx) {
            self.focus.focus(window, cx);
            cx.notify();
        } else {
            self.close(window, cx);
        }
    }

    pub(super) fn close(&self, window: &mut Window, cx: &mut Context<Self>) {
        (self.run)(Command::CloseCover, window, cx);
    }

    pub(super) fn rules(&self) -> RenameRules {
        RenameRules { steps: self.steps.iter().map(|step| step.step.clone()).collect(), with_ending: self.with_ending }
    }

    pub(super) fn use_rules(&mut self, rules: RenameRules, window: &mut Window, cx: &mut Context<Self>) {
        self.steps.clear();
        self.with_ending = rules.with_ending;
        for step in rules.steps {
            self.push(step, window, cx);
        }
        self.focus(window, cx);
        self.look_again(cx);
    }

    /// Adds a step after the others and goes to its first box.
    pub(super) fn add(&mut self, step: RenameStep, window: &mut Window, cx: &mut Context<Self>) {
        self.push(step, window, cx);
        if let Some((_, input)) = self.steps.last().and_then(|step| step.inputs.first()) {
            input.read(cx).focus_handle(cx).focus(window, cx);
        }
        self.look_again(cx);
    }

    fn push(&mut self, step: RenameStep, window: &mut Window, cx: &mut Context<Self>) {
        self.next_id += 1;
        self.steps.push(StepBox::new(self.next_id, step, window, cx));
    }

    pub(super) fn remove(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.steps.retain(|step| step.id != id);
        // The button that had the keyboard is gone.
        self.focus.focus(window, cx);
        self.look_again(cx);
    }

    pub(super) fn shift(&mut self, id: usize, later: bool, cx: &mut Context<Self>) {
        let Some(at) = self.steps.iter().position(|step| step.id == id) else { return };
        let to = if later { at + 1 } else { at.wrapping_sub(1) };
        if to < self.steps.len() {
            self.steps.swap(at, to);
            self.look_again(cx);
        }
    }

    pub(super) fn change_step(&mut self, id: usize, change: impl FnOnce(&mut RenameStep), cx: &mut Context<Self>) {
        if let Some(step) = self.steps.iter_mut().find(|step| step.id == id) {
            change(&mut step.step);
            self.look_again(cx);
        }
    }

    /// Asks for the new names. A later change drops this and asks again.
    pub(super) fn look_again(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        if self.state == State::Renaming {
            return;
        }
        self.state = State::Checking;
        let running = match &self.text {
            Some(text) => self.list.preview_text(text.input.read(cx).value().to_string()),
            None => self.list.preview(self.rules()),
        };
        let Ok(running) = running else {
            // No thread could start. The next change tries again, and nothing can be renamed until then.
            return crate::window::tell("window.busy", cx);
        };
        self.working = cx.spawn(async move |page, cx| {
            while let Some(event) = running.next().await {
                let shown = page.update(cx, |page, cx| {
                    match event {
                        NewNamesEvent::Reading(done, all) => page.state = State::Reading(done, all),
                        NewNamesEvent::Names(names) => {
                            page.names = Arc::new(names);
                            page.state = State::Ready;
                        }
                    }
                    cx.notify();
                });
                if shown.is_err() {
                    return;
                }
            }
        });
    }

    pub(super) fn can_start(&self) -> bool {
        self.state == State::Ready && self.names.changed > 0 && self.names.problems == 0
    }

    pub(super) fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_start() {
            return;
        }
        self.state = State::Renaming;
        let changes = self.list.changes(&self.names);
        (self.run)(Command::Work(FileWork::RenameMany(changes)), window, cx);
        cx.notify();
    }

    /// Whether this page gives these new names now.
    pub fn is_renaming(&self, items: &[(ItemPath, String)]) -> bool {
        self.state == State::Renaming && self.list.changes(&self.names) == items
    }

    /// Its work is over. False when the page stays: the folder has changed, and the names clash now.
    pub fn ended(&mut self, problem: Option<&'static str>, cx: &mut Context<Self>) -> bool {
        if problem != Some(NAMES_CLASH) {
            return true;
        }
        self.state = State::Checking;
        self.look_again(cx);
        false
    }

    pub(super) fn go_to_row(&mut self, row: usize, cx: &mut Context<Self>) {
        self.row = row.min(self.list.items().len().saturating_sub(1));
        self.scroll.scroll_to_item(self.row, ScrollStrategy::Nearest);
        cx.notify();
    }

    /// From one name that does not work to the next, and then to the first again.
    pub(super) fn next_problem(&mut self, cx: &mut Context<Self>) {
        let has_problem = |row: &usize| self.names.lines[*row].problem.is_some();
        let rows = self.names.lines.len();
        if let Some(row) = (self.row + 1..rows).chain(0..rows).find(has_problem) {
            self.go_to_row(row, cx);
        }
    }
}
