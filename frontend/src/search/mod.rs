//! The Ctrl K box: files, apps, Settings pages and commands.
//!
//! This file holds what the box knows and does with keys, `jobs` the work it asks for,
//! `results` what it lists, and `view`, `chips`, `row` and `details` how it looks.

mod chips;
mod details;
mod jobs;
mod results;
mod row;
#[cfg(test)]
#[path = "../../tests/unit/search.rs"]
mod tests;
mod view;
mod words;

use std::{collections::HashMap, rc::Rc, sync::Arc, time::SystemTime};

use backend_core::{
    actions::Situation,
    items::{ItemKind, ItemPath},
    logs::{Job, events},
    navigation::Place,
    organise::LookFor,
    search::{MatchLine, Words, with_filter, with_inside},
    settings::SearchIn,
};
use backend_engine::search::{Apps, Found, InsideFiles, Scope, State};
use gpui::{
    AppContext, Context, Entity, FocusHandle, Image, Pixels, ScrollStrategy, SharedString, Size, Subscription, Task,
    Window, px, size,
};
use gpui_component::{
    VirtualListScrollHandle,
    input::{InputEvent, InputState},
};

use crate::{
    app::{Backend, Command, Organising, Run},
    preview::Cover,
    tools,
    ui::text::t,
};
use results::{Choice, From, Kind, Row, rows};

/// Words that are kept to search them again.
const RECENT: usize = 3;

/// Where to look for files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LookIn {
    Folder,
    Below,
    Drive,
    Everywhere,
}

impl LookIn {
    const ALL: [Self; 4] = [Self::Folder, Self::Below, Self::Drive, Self::Everywhere];

    fn name(self) -> &'static str {
        match self {
            Self::Folder => "search.in.folder",
            Self::Below => "search.in.below",
            Self::Drive => "search.in.drive",
            Self::Everywhere => "search.in.everywhere",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Folder | Self::Below => "folder",
            Self::Drive => "drive",
            Self::Everywhere => "monitor",
        }
    }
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

    text: SharedString,
    apps: Apps,
    files: Vec<Found>,
    total: usize,
    /// Where the words were found inside those files, when that was asked for.
    inside_files: Option<InsideFiles>,
    /// `None` until the first answer for the words, or until it takes longer than a moment.
    files_state: Option<State>,
    /// The answer takes long enough to show placeholders.
    is_slow: bool,
    /// Enter was pressed before the first answer. True when it was Ctrl Enter.
    enter_waits: Option<bool>,
    /// A problem or a reason, as a text key.
    message: Option<&'static str>,

    rows: Vec<Row>,
    heights: Rc<Vec<Size<Pixels>>>,
    /// The heights of all rows together.
    tall: Pixels,
    /// The row that Enter opens.
    selected: usize,
    /// The user moved to that row, so new results must not take it away.
    moved: bool,
    scroll: VirtualListScrollHandle,
    /// By launch id. `None` when asked for, or when the app has none.
    icons: HashMap<String, Option<Arc<Image>>>,

    /// Words that led to something, the last ones first. Gone when the window closes.
    recent: Vec<SharedString>,
    often: Vec<Choice>,
    /// The file beside the list, and what is inside it once the user stays there.
    inside: Option<Inside>,
    cover: Option<Entity<Cover>>,

    // Each holds its job. Replacing or dropping it cancels the work, so an old answer never arrives.
    search_job: Option<[Task<()>; 2]>,
    apps_job: Option<Task<()>>,
    icons_job: Option<Task<()>>,
    open_job: Option<Task<()>>,
    often_job: Option<Task<()>>,
    cover_job: Option<Task<()>>,
}

/// A file, its kind and when it was changed.
type Inside = (ItemPath, ItemKind, Option<SystemTime>);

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
            text: SharedString::default(),
            apps: Arc::default(),
            files: Vec::new(),
            total: 0,
            inside_files: None,
            files_state: None,
            is_slow: false,
            enter_waits: None,
            message: None,
            rows: Vec::new(),
            heights: Rc::default(),
            tall: px(0.),
            selected: 0,
            moved: false,
            scroll: VirtualListScrollHandle::new(),
            icons: HashMap::new(),
            recent: Vec::new(),
            often: Vec::new(),
            inside: None,
            cover: None,
            search_job: None,
            apps_job: None,
            icons_job: None,
            open_job: None,
            often_job: None,
            cover_job: None,
        }
    }

    /// Opens the box. `folder` is the active folder, for searching only there.
    pub fn show(&mut self, folder: Option<ItemPath>, now: Situation, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open {
            self.opening = Some(Job::start(events::PALETTE_OPEN));
            self.before = window.focused(cx);
            self.open = true;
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
        self.load_often(cx);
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
        (self.often_job, self.cover_job, self.cover, self.inside) = (None, None, None, None);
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
            // Opening all files of the PC takes long, so that has to be asked for.
            None if Words::parse(&self.text).is_some_and(|words| words.needs_files()) => LookIn::Below,
            // Reading all drives for each letter would take minutes.
            None if !Backend::engine(cx).search.has_index() => LookIn::Below,
            None => match Backend::engine(cx).settings.read(|now| now.search_in) {
                SearchIn::Folder => LookIn::Below,
                SearchIn::Everywhere => LookIn::Everywhere,
            },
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
        let (has_apps, has_pages) = self.wanted(cx);
        self.rows = rows(&From {
            words: words.as_ref(),
            now: &self.now,
            has_apps,
            has_pages,
            apps: &self.apps,
            files: &self.files,
            lists: &tools::now(cx).lists,
            recent: &self.recent,
            often: &self.often,
            is_waiting: self.is_slow && self.is_searching(),
        });
        let height = |row: &Row| {
            let has_line = matches!(row, Row::Choice(choice) if self.line_in(choice).is_some());
            size(px(0.), if matches!(row, Row::Title(..)) { row::TITLE } else { row::height(has_line) })
        };
        self.heights = Rc::new(self.rows.iter().map(height).collect());
        self.tall = self.heights.iter().fold(px(0.), |tall, row| tall + row.height);
        let choices = || self.rows.iter().enumerate().filter_map(|(at, row)| Some((at, row.choice()?)));
        let same = selected.and_then(|old| choices().find(|(_, choice)| choice.key() == old));
        self.moved &= same.is_some();
        let first = || choices().find(|(_, choice)| !choice.is_blocked()).or_else(|| choices().next());
        // Before anything is typed, Enter must not start something by accident.
        let is_asked = words.is_some();
        let to = same.or_else(|| first().filter(|_| is_asked)).map_or(0, |(at, _)| at);
        if self.moved && to != self.selected {
            // Better results came in above it, so follow it.
            self.scroll.scroll_to_item(to, ScrollStrategy::Nearest);
        }
        self.selected = to;
        self.look_inside(cx);
        cx.notify();
    }

    /// Whether the user wants apps and pages of Windows Settings among the results.
    fn wanted(&self, cx: &Context<Self>) -> (bool, bool) {
        Backend::engine(cx).settings.read(|now| (now.search_apps, now.search_pages))
    }

    fn show_only(&mut self, kind: Option<Kind>, window: &mut Window, cx: &mut Context<Self>) {
        let has_text = matches!(kind, Some(Kind::Files));
        // Only files have a text inside, and "All" means names too.
        let text = if has_text { self.text.to_string() } else { with_inside(&self.text, false) };
        self.set_text(with_filter(&text, "type", kind.and_then(Kind::typed)), window, cx);
    }

    /// Looks for the words inside files, or in names again.
    fn look_inside_files(&mut self, is_on: bool, window: &mut Window, cx: &mut Context<Self>) {
        let kind = Words::parse(&self.text).as_ref().and_then(Words::wanted).and_then(Kind::of);
        let text = if is_on && kind.is_some() { with_filter(&self.text, "type", None) } else { self.text.to_string() };
        self.set_text(with_inside(&text, is_on), window, cx);
    }

    /// Everything that changes the search goes through the text, so what is typed is always what is searched.
    fn set_text(&mut self, text: impl Into<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        let text = text.into();
        self.input.update(cx, |input, cx| input.set_value(text.clone(), window, cx));
        self.text = text;
        self.search(window, cx);
    }

    /// The line inside a file that has the words.
    fn line_in(&self, choice: &Choice) -> Option<&MatchLine> {
        let Choice::File(found) = choice else { return None };
        self.inside_files.as_ref()?.lines.get(&found.path).filter(|line| !line.text.is_empty())
    }

    fn look_at(&mut self, place: LookIn, window: &mut Window, cx: &mut Context<Self>) {
        self.look_in = Some(place);
        // They may be from outside the new place.
        self.files.clear();
        self.search(window, cx);
    }

    /// Whether more files may come.
    fn is_searching(&self) -> bool {
        self.search_job.is_some() && self.files_state != Some(State::Complete)
    }

    fn selected(&self) -> Option<&Choice> {
        self.rows.get(self.selected)?.choice()
    }

    /// Moves the selection by some results. Titles are passed over.
    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let choices: Vec<usize> = (0..self.rows.len()).filter(|at| self.rows[*at].choice().is_some()).collect();
        let now = choices.partition_point(|at| *at < self.selected);
        let is_first = self.selected().is_none();
        let Some(last) = choices.len().checked_sub(1) else { return };
        let to = match by {
            // One step at the end goes around to the other end. Larger steps stop there.
            1 if now >= last || is_first => 0,
            -1 if now == 0 => last,
            _ => now.saturating_add_signed(by).min(last),
        };
        (self.selected, self.moved, self.message) = (choices[to], true, None);
        // The title above the first result comes into view with it.
        let show = if to == 0 { 0 } else { self.selected };
        self.scroll.scroll_to_item(show, ScrollStrategy::Nearest);
        self.look_inside(cx);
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
            Choice::List(list) => self.finish(Command::Go(Place::List(list.id)), window, cx),
            Choice::File(found) => self.open_file(found.path, reveal, window, cx),
            Choice::Words(words) => self.set_text(words, window, cx),
        }
    }

    /// What would be saved now. Only files can be found again, not apps or commands.
    fn to_save(&self, cx: &Context<Self>) -> Option<LookFor> {
        let words = self.text.trim();
        if words.is_empty() || !Kind::is_on_disk(Words::parse(words).as_ref()) {
            return None;
        }
        let folder = match self.scope(cx) {
            Scope::Everywhere => None,
            Scope::Folder(folder) | Scope::Below(folder) => Some(folder),
        };
        Some(LookFor { words: words.to_owned(), folder })
    }

    fn save_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(search) = self.to_save(cx) {
            self.finish(Command::Organise(Organising::SaveSearch(search)), window, cx);
        }
    }

    /// The file or folder that is selected, for what can be done with a path.
    fn selected_path(&self) -> Option<ItemPath> {
        match self.selected()? {
            Choice::File(found) => Some(found.path.clone()),
            _ => None,
        }
    }

    /// Keeps the words that led to something.
    fn remember(&mut self) {
        let words: SharedString = self.text.trim().to_owned().into();
        if !words.is_empty() {
            self.recent.retain(|old| *old != words);
            self.recent.insert(0, words);
            self.recent.truncate(RECENT);
        }
    }

    /// Closes the box and lets the window do the rest.
    fn finish(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        self.remember();
        self.close(window, cx);
        let run = self.run.clone();
        // Later, because the window may ask this box something while it runs the command.
        window.defer(cx, move |window, cx| run(command, window, cx));
    }
}
