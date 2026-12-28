//! What the box lists: commands, apps, Settings pages and files, in groups with the best first.

use std::cmp::Reverse;

use backend_core::{
    actions::{ACTIONS, Action, ActionId, Needs, Situation, own::OwnCommand},
    items::ItemKind,
    organise::List,
    search::{Place, Wanted, Words, small_letter},
};
use backend_engine::search::{App, Found, SETTINGS_PAGES, SettingsPage};

use gpui::SharedString;

use super::words::page_name;
use crate::{tools, ui::text::t};

/// Of the small groups, this many are shown together with the others. Each group's own chip shows all.
const FEW: usize = 5;
/// The same for files, which people look for most.
const FEW_FILES: usize = 12;
/// Of each group before anything is typed.
const AT_START: usize = 2;
/// The commands that are listed then.
const FIRST: [ActionId; AT_START] = [ActionId::OpenSettings, ActionId::OpenTerminal];
/// Lines that stand for files that are still being looked for.
const WAITING: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Files,
    Folders,
    Apps,
    Commands,
    Pages,
    Lists,
    Workspaces,
    /// Before anything is typed: what was searched before, and what is used a lot.
    Recent,
    Often,
}

impl Kind {
    /// Those with a chip of their own.
    pub const CHIPS: [Self; 4] = [Self::Files, Self::Folders, Self::Apps, Self::Pages];

    pub fn title(self) -> &'static str {
        t(match self {
            Self::Files => "search.group.files",
            Self::Folders => "search.group.folders",
            Self::Apps => "search.group.apps",
            Self::Commands => "search.group.commands",
            Self::Pages => "search.group.pages",
            Self::Lists => "search.group.lists",
            Self::Workspaces => "search.group.workspaces",
            Self::Recent => "search.group.recent",
            Self::Often => "search.group.often",
        })
    }

    /// The group that holds everything of this kind.
    pub fn of(wanted: &Wanted) -> Option<Self> {
        match wanted {
            Wanted::Files => Some(Self::Files),
            Wanted::Folders => Some(Self::Folders),
            Wanted::Apps => Some(Self::Apps),
            Wanted::Pages => Some(Self::Pages),
            // Other chips are not on then, but the filter is.
            Wanted::Media(_) | Wanted::Ending(_) => None,
        }
    }

    /// The only group that can have results.
    pub fn only(words: &Words) -> Option<Self> {
        match words.wanted() {
            Some(Wanted::Media(_) | Wanted::Ending(_)) => Some(Self::Files),
            Some(wanted) => Self::of(wanted),
            None => words.needs_files().then_some(Self::Files),
        }
    }

    /// What is typed for a chip.
    pub fn typed(self) -> Option<&'static str> {
        match self {
            Self::Files => Some("file"),
            Self::Folders => Some("folder"),
            Self::Apps => Some("app"),
            Self::Pages => Some("setting"),
            Self::Commands | Self::Lists | Self::Workspaces | Self::Recent | Self::Often => None,
        }
    }

    /// Whether the engine must look for files.
    pub fn is_on_disk(words: Option<&Words>) -> bool {
        !matches!(words.and_then(Words::wanted), Some(Wanted::Apps | Wanted::Pages))
    }
}

/// One result that can be opened.
#[derive(Clone, Debug)]
pub enum Choice {
    /// A command, and what is missing before it can run.
    Command(&'static Action, Option<Needs>),
    /// One that the user added, and what is missing before it can run.
    Own(OwnCommand, Option<Needs>),
    App(App),
    Page(&'static SettingsPage),
    File(Found),
    /// A tag, a collection or a saved search.
    List(List),
    Workspace(SharedString),
    /// Words that were searched before.
    Words(SharedString),
}

impl Choice {
    pub fn name(&self) -> &str {
        match self {
            Self::Command(action, _) => t(action.name),
            Self::Own(command, _) => &command.name,
            Self::App(app) => &app.name,
            Self::Page(page) => page_name(page.code),
            Self::File(found) => &found.item.name,
            Self::List(list) => &list.name,
            Self::Words(words) | Self::Workspace(words) => words,
        }
    }

    pub fn kind_name(&self) -> &'static str {
        t(match self {
            Self::Command(..) | Self::Own(..) => "search.kind.command",
            Self::App(_) => "search.kind.app",
            Self::Page(_) => "search.kind.page",
            Self::File(found) if found.item.kind == ItemKind::Folder => "search.kind.folder",
            Self::File(_) => "search.kind.file",
            Self::List(list) => tools::kind_name(list.kind),
            Self::Workspace(_) => "search.kind.workspace",
            Self::Words(_) => "search.group.recent",
        })
    }

    pub fn is_blocked(&self) -> bool {
        matches!(self, Self::Command(_, Some(_)) | Self::Own(_, Some(_)))
    }

    /// The same text for the same thing, also when its place in the list, size or date is new.
    pub fn key(&self) -> String {
        match self {
            Self::Command(action, _) => format!("command {}", action.name),
            Self::Own(OwnCommand { name, program, arguments }, _) => format!("own {name} {program} {arguments}"),
            Self::App(app) => format!("app {}", app.launch_id),
            Self::Page(page) => format!("page {}", page.code),
            Self::File(found) => format!("file {}", found.path.display()),
            Self::List(list) => format!("list {}", list.id.0),
            Self::Workspace(name) => format!("workspace {name}"),
            Self::Words(words) => format!("words {words}"),
        }
    }
}

/// One line of the list.
#[derive(Clone, Debug)]
pub enum Row {
    /// A group, and how many there are when only some of them are shown.
    Title(Kind, Option<usize>),
    Choice(Choice),
    /// Stands for something that is still being looked for.
    Waiting(usize),
}

impl Row {
    pub fn choice(&self) -> Option<&Choice> {
        match self {
            Self::Choice(choice) => Some(choice),
            Self::Title(..) | Self::Waiting(_) => None,
        }
    }
}

/// What the rows are made from.
pub struct From<'a> {
    pub words: Option<&'a Words>,
    pub now: &'a Situation,
    /// Commands of the user.
    pub own: &'a [OwnCommand],
    /// What the user wants to find.
    pub has_apps: bool,
    pub has_pages: bool,
    pub apps: &'a [App],
    /// Already searched and in order.
    pub files: &'a [Found],
    /// Tags, collections and saved searches.
    pub lists: &'a [List],
    pub recent: &'a [SharedString],
    pub often: &'a [Choice],
    pub workspaces: &'a [SharedString],
    /// More files may come, and it takes a while.
    pub is_waiting: bool,
}

/// All rows for what was typed.
pub fn rows(from: &From) -> Vec<Row> {
    let words = from.words;
    let place = |name: &str| words.map_or(Some(Place::Inside), |words| place(words, name));
    let only = words.and_then(Kind::only);
    // Only files and folders have a size and a date.
    let is_filtered = only.is_none() && words.is_some_and(|words| !words.is_plain());
    let wanted = |kind| match only {
        Some(only) => only == kind,
        None => !is_filtered || matches!(kind, Kind::Files | Kind::Folders),
    };
    let is_asked = words.is_some();
    let few = |few| if only.is_some() { usize::MAX } else { few };
    let mut groups: Vec<(Option<Place>, Vec<Row>)> = Vec::new();

    for (kind, item) in [(Kind::Files, ItemKind::File), (Kind::Folders, ItemKind::Folder)] {
        if !wanted(kind) {
            continue;
        }
        let found = || from.files.iter().filter(move |found| found.item.kind == item);
        let best = found().next().and_then(|found| place(&found.item.name));
        let limit = few(if kind == Kind::Files { FEW_FILES } else { FEW });
        let is_waiting = from.is_waiting && from.files.is_empty() && (kind == Kind::Files || only.is_some());
        let mut rows = group(kind, found().count(), found().take(limit).cloned().map(Choice::File));
        if is_waiting {
            rows.push(Row::Title(kind, None));
            rows.extend((0..WAITING).map(Row::Waiting));
        }
        groups.push((best, rows));
    }
    let mut add = |kind, mut found: Vec<(Place, bool, usize)>, choice: &dyn Fn(usize) -> Choice, limit| {
        // The sort keeps equal ones in their order: apps by name, commands as in the list.
        found.sort_by_key(|(place, is_blocked, _)| (Reverse(*place), *is_blocked));
        let best = found.first().map(|(place, ..)| *place);
        // Only what is shown is copied.
        groups.push((best, group(kind, found.len(), found.iter().take(limit).map(|(.., at)| choice(*at)))));
    };
    if is_asked && from.has_apps && wanted(Kind::Apps) {
        let found = from.apps.iter().enumerate().filter_map(|(at, app)| Some((place(&app.name)?, false, at)));
        add(Kind::Apps, found.collect(), &|at| Choice::App(from.apps[at].clone()), few(FEW));
    }
    if is_asked && wanted(Kind::Lists) {
        let found = from.lists.iter().enumerate().filter_map(|(at, list)| Some((place(&list.name)?, false, at)));
        add(Kind::Lists, found.collect(), &|at| Choice::List(from.lists[at].clone()), few(FEW));
    }
    if is_asked && wanted(Kind::Workspaces) {
        let found = from.workspaces.iter().enumerate().filter_map(|(at, name)| Some((place(name)?, false, at)));
        add(Kind::Workspaces, found.collect(), &|at| Choice::Workspace(from.workspaces[at].clone()), few(FEW));
    }
    if wanted(Kind::Commands) {
        let own = from.own.iter().enumerate().filter(|_| is_asked).filter_map(|(at, command)| {
            Some((place(&command.name)?, own_blocked(command, from.now).is_some(), ACTIONS.len() + at))
        });
        let commands = ACTIONS.iter().enumerate().filter(|(_, action)| match action.id {
            ActionId::ShowCommands => false,
            id => is_asked || FIRST.contains(&id),
        });
        let found = commands
            .filter_map(|(at, action)| Some((place(t(action.name))?, action.blocked_by(from.now).is_some(), at)));
        let choice = |at: usize| match ACTIONS.get(at) {
            Some(action) => Choice::Command(action, action.blocked_by(from.now)),
            None => {
                let command = &from.own[at - ACTIONS.len()];
                Choice::Own(command.clone(), own_blocked(command, from.now))
            }
        };
        add(Kind::Commands, own.chain(found).collect(), &choice, few(FEW));
    }
    if is_asked && from.has_pages && wanted(Kind::Pages) {
        let pages = SETTINGS_PAGES.iter().enumerate();
        let found = pages.filter_map(|(at, page)| Some((place(page_name(page.code))?, false, at)));
        add(Kind::Pages, found.collect(), &|at| Choice::Page(&SETTINGS_PAGES[at]), few(FEW));
    }
    // The group with the best match comes first, so an exact file name is above a half matching command.
    // "undo" is all of the command's name, but for "undo.rs" the ending is missing.
    let lacks_ending = |rows: &[Row]| matches!(rows.first(), Some(Row::Title(Kind::Files, _)));
    groups.sort_by_key(|(best, rows)| (Reverse(*best), *best == Some(Place::Exact) && lacks_ending(rows)));
    let mut rows = Vec::new();
    if !is_asked {
        rows = group(Kind::Recent, 0, from.recent.iter().take(AT_START).cloned().map(Choice::Words));
        rows.extend(group(Kind::Often, 0, from.often.iter().take(AT_START).cloned()));
    }
    rows.extend(groups.into_iter().flat_map(|(_, rows)| rows));
    rows
}

fn own_blocked(command: &OwnCommand, now: &Situation) -> Option<Needs> {
    match now {
        now if !now.in_folder => Some(Needs::Folder),
        now if command.needs_items() && now.selected == 0 => Some(Needs::Selection),
        _ => None,
    }
}

/// A title and what belongs to it, or nothing at all.
fn group(kind: Kind, total: usize, shown: impl Iterator<Item = Choice>) -> Vec<Row> {
    let mut rows = vec![Row::Title(kind, None)];
    rows.extend(shown.map(Row::Choice));
    if rows.len() == 1 {
        return Vec::new();
    }
    if rows.len() <= total {
        rows[0] = Row::Title(kind, Some(total));
    }
    rows
}

/// How well a name matches.
pub fn place(words: &Words, name: &str) -> Option<Place> {
    let small: String = name.chars().map(small_letter).collect();
    words.place(small.as_bytes())
}

#[cfg(test)]
#[path = "../../tests/unit/search/results.rs"]
mod tests;
