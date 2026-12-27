//! The Ctrl K box: files, apps, Settings pages and commands.
//!
//! This file holds what the box knows and does with keys, `jobs` the work it asks for,
//! `results` what it lists, and `view` and `details` how it looks.

mod details;
mod jobs;
mod results;
#[cfg(test)]
mod tests;
mod view;
mod words;

use std::{collections::HashMap, rc::Rc, sync::Arc};

use backend_core::{
    actions::Situation,
    items::ItemPath,
    logs::{Job, events},
    search::Words,
};
use backend_engine::search::{Apps, Found, Scope, State};
use gpui::{
    AppContext, Context, Entity, FocusHandle, Image, Pixels, ScrollStrategy, SharedString, Size, Subscription, Task,
    Window, px, size,
};
use gpui_component::{
    VirtualListScrollHandle,
    input::{InputEvent, InputState},
};

use crate::{
    app::{Backend, Command, Run},
    ui::text::t,
};
use results::{Choice, Kind, Row, rows};

/// Where to look for files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LookIn {
    Folder,
    Below,
    Drive,
    Everywhere,
}

/// Hidden until [`Palette::show`].
pub struct Palette {
    run: Run,
    input: Entity<InputState>,
    _typed: Subscription,
    /// Keeps Tab inside the box.
    trap: FocusHandle,
    open: bool,
    opening: Option<Job>,
    /// What had the keyboard before.
    before: Option<FocusHandle>,
    folder: Option<ItemPath>,
    now: Situation,
    /// The user's choice. Without one it depends on the index.
    look_in: Option<LookIn>,
    only: Option<Kind>,

    text: SharedString,
    apps: Apps,
    files: Vec<Found>,
    total: usize,
    /// `None` until the first answer for the words, or until it takes longer than a moment.
    files_state: Option<State>,
    /// Enter was pressed before the first answer. True when it was Ctrl Enter.
    enter_waits: Option<bool>,
    /// A problem or a reason, as a text key.
    message: Option<&'static str>,

    rows: Vec<Row>,
    heights: Rc<Vec<Size<Pixels>>>,
    /// The row that Enter opens.
    selected: usize,
    /// The user moved to that row, so new results must not take it away.
    moved: bool,
    scroll: VirtualListScrollHandle,
    /// By launch id. `None` when asked for, or when the app has none.
    icons: HashMap<String, Option<Arc<Image>>>,

    // Each holds its job. Replacing or dropping it cancels the work, so an old answer never arrives.
    search_job: Option<[Task<()>; 2]>,
    apps_job: Option<Task<()>>,
    icons_job: Option<Task<()>>,
    open_job: Option<Task<()>>,
}

impl Palette {
    pub fn new(run: Run, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(t("search.placeholder")));
        let typed = cx.subscribe_in(&input, window, |this, input, event: &InputEvent, window, cx| {
            if this.open && matches!(event, InputEvent::Change) {
                this.text = input.read(cx).value();
                this.search(window, cx);
            }
        });
        Self {
            run,
            input,
            _typed: typed,
            trap: cx.focus_handle(),
            open: false,
            opening: None,
            before: None,
            folder: None,
            now: Situation::default(),
            look_in: None,
            only: None,
            text: SharedString::default(),
            apps: Arc::default(),
            files: Vec::new(),
            total: 0,
            files_state: None,
            enter_waits: None,
            message: None,
            rows: Vec::new(),
            heights: Rc::default(),
            selected: 0,
            moved: false,
            scroll: VirtualListScrollHandle::new(),
            icons: HashMap::new(),
            search_job: None,
            apps_job: None,
            icons_job: None,
            open_job: None,
        }
    }

    /// Opens the box. `folder` is the active folder, for searching only there.
    pub fn show(&mut self, folder: Option<ItemPath>, now: Situation, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open {
            self.opening = Some(Job::start(events::PALETTE_OPEN));
            self.before = window.focused(cx);
            self.open = true;
            self.only = None;
        }
        (self.folder, self.now) = (folder, now);
        self.text = SharedString::default();
        self.input.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        self.apps = Backend::engine(cx).search.apps();
        self.search(window, cx);
        self.load_apps(cx);
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Closes the box, stops its work and gives the keyboard back.
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = false;
        (self.search_job, self.apps_job, self.icons_job, self.open_job) = (None, None, None, None);
        // An icon that was asked for but has not come must be asked for again.
        self.icons.retain(|_, icon| icon.is_some());
        (self.rows, self.files, self.message) = (Vec::new(), Vec::new(), None);
        match self.before.take() {
            Some(before) => before.focus(window, cx),
            None => window.blur(cx),
        }
        cx.notify();
    }

    fn look_in(&self, cx: &Context<Self>) -> LookIn {
        match self.look_in {
            _ if self.folder.is_none() => LookIn::Everywhere,
            Some(chosen) => chosen,
            // Reading all drives for each letter would take minutes.
            None if !Backend::engine(cx).search.has_index() => LookIn::Below,
            None => LookIn::Everywhere,
        }
    }

    fn scope(&self, cx: &Context<Self>) -> Scope {
        let Some(folder) = &self.folder else { return Scope::Everywhere };
        match self.look_in(cx) {
            LookIn::Folder => Scope::Folder(folder.clone()),
            LookIn::Below => Scope::Below(folder.clone()),
            LookIn::Drive => Scope::Below(folder.ancestors().last().unwrap_or(folder).into()),
            LookIn::Everywhere => Scope::Everywhere,
        }
    }

    /// Makes the rows, and keeps the selected one when the user chose it.
    fn list(&mut self, cx: &mut Context<Self>) {
        let words = Words::parse(&self.text);
        let selected = self.selected().filter(|_| self.moved).map(Choice::key);
        self.rows = rows(words.as_ref(), self.only, &self.now, &self.apps, &self.files);
        let height = |row: &Row| size(px(0.), if matches!(row, Row::Title(_)) { view::TITLE } else { view::ROW });
        self.heights = Rc::new(self.rows.iter().map(height).collect());
        let choices = || self.rows.iter().enumerate().filter_map(|(at, row)| Some((at, row.choice()?)));
        let same = selected.and_then(|old| choices().find(|(_, choice)| choice.key() == old));
        self.moved &= same.is_some();
        let first = || choices().find(|(_, choice)| !choice.is_blocked()).or_else(|| choices().next());
        let to = same.or_else(first).map_or(0, |(at, _)| at);
        if self.moved && to != self.selected {
            // Better results came in above it, so follow it.
            self.scroll.scroll_to_item(to, ScrollStrategy::Nearest);
        }
        self.selected = to;
        cx.notify();
    }

    fn selected(&self) -> Option<&Choice> {
        self.rows.get(self.selected)?.choice()
    }

    /// Moves the selection by some results. Titles are passed over.
    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let choices: Vec<usize> = (0..self.rows.len()).filter(|at| self.rows[*at].choice().is_some()).collect();
        let now = choices.partition_point(|at| *at < self.selected);
        let Some(last) = choices.len().checked_sub(1) else { return };
        let to = match by {
            // One step at the end goes around to the other end. Larger steps stop there.
            1 if now >= last => 0,
            -1 if now == 0 => last,
            _ => now.saturating_add_signed(by).min(last),
        };
        (self.selected, self.moved, self.message) = (choices[to], true, None);
        // The title above the first result comes into view with it.
        let show = if to == 0 { 0 } else { self.selected };
        self.scroll.scroll_to_item(show, ScrollStrategy::Nearest);
        cx.notify();
    }

    /// Enter, or Ctrl Enter to `reveal`.
    fn enter(&mut self, reveal: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.search_job.is_some() && self.files_state.is_none() && !self.moved {
            self.enter_waits = Some(reveal);
        } else {
            self.open_selected(reveal, window, cx);
        }
    }

    fn open_selected(&mut self, reveal: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(choice) = self.selected().cloned() {
            self.choose(choice, reveal, window, cx);
        }
    }

    /// Selects and opens a result, or shows a file in its folder.
    fn choose(&mut self, choice: Choice, reveal: bool, window: &mut Window, cx: &mut Context<Self>) {
        let key = choice.key();
        if let Some(at) = self.rows.iter().position(|row| row.choice().is_some_and(|other| other.key() == key)) {
            (self.selected, self.moved) = (at, true);
        }
        match choice {
            Choice::Command(_, Some(needs)) => {
                self.message = Some(words::reason_key(needs));
                cx.notify();
            }
            Choice::Command(action, None) => self.finish(Command::Action(action.id), window, cx),
            Choice::App(app) => self.finish(Command::StartApp(app.launch_id), window, cx),
            Choice::Page(page) => self.finish(Command::OpenSettingsPage(page.address), window, cx),
            Choice::File(found) => self.open_file(found.path, reveal, window, cx),
        }
    }

    /// Closes the box and lets the window do the rest.
    fn finish(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        self.close(window, cx);
        let run = self.run.clone();
        // Later, because the window may ask this box something while it runs the command.
        window.defer(cx, move |window, cx| run(command, window, cx));
    }
}
