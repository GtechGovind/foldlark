//! The page with the rules of one folder. It shows where every file would go before anything is moved.

use std::{path::PathBuf, time::Duration};

use backend_core::{items::ItemPath, operations::is_same};
use backend_engine::rules::{FolderRules, SortRule, Trial};
use gpui::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, PathPromptOptions, Subscription, Task,
    UniformListScrollHandle, Window,
};
use gpui_component::input::{InputEvent, InputState};

use super::cover::on_escape;
use crate::{
    app::{self, Backend, Command, FileWork, Run},
    ui::text::t,
};

/// The trial waits until nobody types for this long.
const PAUSE: Duration = Duration::from_millis(250);

pub struct RulesPage {
    pub(super) run: Run,
    pub(super) focus: FocusHandle,
    pub(super) folder: ItemPath,
    pub(super) cards: Vec<Card>,
    next_id: usize,
    pub(super) as_they_arrive: bool,
    pub(super) found: Found,
    pub(super) row: usize,
    pub(super) scroll: UniformListScrollHandle,
    working: Task<()>,
    _escape: Subscription,
}

pub(super) enum Found {
    Looking,
    Trial(Trial),
    Failed(&'static str),
}

pub(super) struct Card {
    pub id: usize,
    pub names: Entity<InputState>,
    pub to: Entity<InputState>,
    _events: [Subscription; 2],
}

impl Card {
    pub fn rule(&self, cx: &App) -> SortRule {
        let text = |input: &Entity<InputState>| input.read(cx).value().trim().to_owned();
        SortRule { names: text(&self.names), to: text(&self.to) }
    }
}

impl RulesPage {
    pub fn new(folder: ItemPath, run: Run, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let escape = on_escape(&focus, cx, |page, window, cx| (page.run)(Command::CloseCover, window, cx));
        let all = Backend::engine(cx).settings.read(|settings| settings.folder_rules.clone());
        let mine = all.into_iter().find(|set| is_same(&set.folder, &folder)).unwrap_or_default();
        let mut page = Self {
            run,
            focus,
            folder,
            cards: Vec::new(),
            next_id: 0,
            as_they_arrive: mine.as_they_arrive,
            found: Found::Looking,
            row: 0,
            scroll: UniformListScrollHandle::new(),
            working: Task::ready(()),
            _escape: escape,
        };
        mine.rules.into_iter().for_each(|rule| page.add(rule, window, cx));
        if page.cards.is_empty() {
            page.add(SortRule::default(), window, cx);
        }
        page
    }

    /// Ready to type when there is nothing yet.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        match self.cards.as_slice() {
            [only] if only.rule(cx) == SortRule::default() => only.names.read(cx).focus_handle(cx).focus(window, cx),
            _ => self.focus.focus(window, cx),
        }
    }

    pub(super) fn add(&mut self, rule: SortRule, window: &mut Window, cx: &mut Context<Self>) {
        let mut input = |label, text: String| {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(t(label)).default_value(text));
            let events = cx.subscribe(&input, |page: &mut Self, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    page.look_again(cx);
                }
            });
            (input, events)
        };
        let (names, first) = input("tools.rules.names", rule.names);
        let (to, second) = input("tools.rules.to", rule.to);
        self.cards.push(Card { id: self.next_id, names, to, _events: [first, second] });
        self.next_id += 1;
        self.look_again(cx);
    }

    /// The rules of all folders, with those of this page as they are now. Empty ones are left out.
    fn all(&self, cx: &App) -> Vec<FolderRules> {
        let mut all = Backend::engine(cx).settings.read(|settings| settings.folder_rules.clone());
        let rules: Vec<_> =
            self.cards.iter().map(|card| card.rule(cx)).filter(|rule| *rule != SortRule::default()).collect();
        let at = all.iter().position(|set| is_same(&set.folder, &self.folder));
        let mine = FolderRules { folder: self.folder.clone(), as_they_arrive: self.as_they_arrive, rules };
        match (at, mine.rules.is_empty()) {
            (Some(at), true) => _ = all.remove(at),
            (Some(at), false) => all[at] = mine,
            (None, true) => {}
            (None, false) => all.push(mine),
        }
        all
    }

    fn is_valid(&self, cx: &App) -> bool {
        let mut rules = self.cards.iter().map(|card| card.rule(cx));
        rules.all(|rule| rule == SortRule::default() || rule.problem().is_none())
    }

    pub(super) fn can_save(&self, cx: &App) -> bool {
        // Before the settings are locked, because it reads them too.
        let all = self.all(cx);
        self.is_valid(cx) && Backend::engine(cx).settings.read(|settings| settings.folder_rules != all)
    }

    pub(super) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.can_save(cx) {
            let all = self.all(cx);
            app::change_settings(move |settings| settings.folder_rules = all, cx);
            (self.run)(Command::CloseCover, window, cx);
        }
    }

    pub(super) fn can_sort(&self, cx: &App) -> bool {
        self.is_valid(cx)
            && matches!(&self.found, Found::Trial(trial) if trial.lines.iter().any(|line| line.to.is_ok()))
    }

    /// Does exactly what the list shows, and keeps the rules.
    pub(super) fn sort(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Found::Trial(trial) = &self.found else { return };
        if !self.can_sort(cx) {
            return;
        }
        let moves = trial.moves();
        self.save(window, cx);
        (self.run)(Command::Work(FileWork::Sort(moves)), window, cx);
        (self.run)(Command::CloseCover, window, cx);
    }

    /// Finds out again where the files would go. What was found for older rules is no longer shown.
    pub(super) fn look_again(&mut self, cx: &mut Context<Self>) {
        self.found = Found::Looking;
        self.working = cx.spawn(async move |page, cx| {
            cx.background_executor().timer(PAUSE).await;
            let trial = page.update(cx, |page, cx| {
                let all = page.all(cx);
                Backend::engine(cx).rules.trial(page.folder.clone(), all)
            });
            // The page may be closed by now.
            let Ok(trial) = trial else { return };
            let found = match trial {
                Ok(trial) => trial.next().await.unwrap_or(Err("failed")),
                Err(_) => Err("failed"),
            };
            let _ = page.update(cx, |page, cx| {
                page.found = found.map_or_else(Found::Failed, Found::Trial);
                page.row = 0;
                cx.notify();
            });
        });
        cx.notify();
    }

    pub(super) fn remove(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.cards.retain(|card| card.id != id);
        // The button that had the keyboard is gone.
        self.focus.focus(window, cx);
        self.look_again(cx);
    }

    /// The first rule that fits decides, so their order counts.
    pub(super) fn move_up(&mut self, id: usize, cx: &mut Context<Self>) {
        if let Some(at) = self.cards.iter().position(|card| card.id == id).filter(|at| *at > 0) {
            self.cards.swap(at, at - 1);
            self.look_again(cx);
        }
    }

    pub(super) fn add_mark(&mut self, id: usize, mark: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(card) = self.cards.iter().find(|card| card.id == id) else { return };
        card.to.update(cx, |input, cx| {
            input.set_value(format!("{}{mark}", input.value()), window, cx);
            input.focus(window, cx);
        });
        self.look_again(cx);
    }

    /// Lets the user choose a folder in the window of Windows.
    pub(super) fn choose(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: false, directories: true, multiple: false, prompt: None };
        let chosen = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |page, cx| {
            // Nothing chosen, or the window of Windows did not open.
            let Ok(Ok(Some(mut paths))) = chosen.await else { return };
            let Some(path) = paths.pop() else { return };
            let _ = page.update_in(cx, |page, window, cx| page.set_folder(id, path, window, cx));
        })
        .detach();
    }

    fn set_folder(&mut self, id: usize, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(card) = self.cards.iter().find(|card| card.id == id) else { return };
        let text = path.to_string_lossy().into_owned();
        card.to.update(cx, |input, cx| input.set_value(text, window, cx));
        self.look_again(cx);
    }
}
