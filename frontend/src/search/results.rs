//! What the box lists: commands, apps, Settings pages and files, in groups with the best first.

use std::cmp::Reverse;

use backend_core::{
    actions::{ACTIONS, Action, ActionId, Needs, Situation},
    items::ItemKind,
    search::{Place, Words, small_letter},
};
use backend_engine::search::{App, Found, SETTINGS_PAGES, SettingsPage};

use super::words::page_name;
use crate::ui::text::t;

/// Of the small groups, this many are shown together with the others. Each group's own tab shows all.
const FEW: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Commands,
    Apps,
    Pages,
    Files,
}

impl Kind {
    pub const ALL: [Self; 4] = [Self::Files, Self::Apps, Self::Commands, Self::Pages];

    pub fn title(self) -> &'static str {
        t(match self {
            Self::Commands => "search.group.commands",
            Self::Apps => "search.group.apps",
            Self::Pages => "search.group.pages",
            Self::Files => "search.group.files",
        })
    }
}

/// One result that can be opened.
#[derive(Clone, Debug)]
pub enum Choice {
    /// A command, and what is missing before it can run.
    Command(&'static Action, Option<Needs>),
    App(App),
    Page(&'static SettingsPage),
    File(Found),
}

impl Choice {
    pub fn name(&self) -> &str {
        match self {
            Self::Command(action, _) => t(action.name),
            Self::App(app) => &app.name,
            Self::Page(page) => page_name(page.code),
            Self::File(found) => &found.item.name,
        }
    }

    pub fn kind_name(&self) -> &'static str {
        t(match self {
            Self::Command(..) => "search.kind.command",
            Self::App(_) => "search.kind.app",
            Self::Page(_) => "search.kind.page",
            Self::File(found) if found.item.kind == ItemKind::Folder => "search.kind.folder",
            Self::File(_) => "search.kind.file",
        })
    }

    pub fn is_blocked(&self) -> bool {
        matches!(self, Self::Command(_, Some(_)))
    }

    /// The same text for the same thing, also when its place in the list, size or date is new.
    pub fn key(&self) -> String {
        match self {
            Self::Command(action, _) => format!("command {}", action.name),
            Self::App(app) => format!("app {}", app.launch_id),
            Self::Page(page) => format!("page {}", page.code),
            Self::File(found) => format!("file {}", found.path.display()),
        }
    }
}

/// One line of the list.
#[derive(Clone, Debug)]
pub enum Row {
    Title(Kind),
    Choice(Choice),
}

impl Row {
    pub fn choice(&self) -> Option<&Choice> {
        match self {
            Self::Title(_) => None,
            Self::Choice(choice) => Some(choice),
        }
    }
}

/// All rows for what was typed. `files` are already searched and in order.
pub fn rows(words: Option<&Words>, only: Option<Kind>, now: &Situation, apps: &[App], files: &[Found]) -> Vec<Row> {
    let place = |name: &str| words.map_or(Some(Place::Inside), |words| place(words, name));
    let mut groups: Vec<(Kind, Option<Place>, Vec<Choice>)> = Vec::new();
    let mut add = |kind, mut choices: Vec<(Place, Choice)>, limit| {
        // The sort keeps equal ones in their order: apps by name, commands as in the list.
        choices.sort_by_key(|(place, choice)| (Reverse(*place), choice.is_blocked()));
        let best = choices.first().map(|(place, _)| *place);
        groups.push((kind, best, choices.into_iter().take(limit).map(|(_, choice)| choice).collect()));
    };
    let wanted = |kind| only.is_none_or(|only| only == kind);
    // Before anything is typed, all commands are there to look through.
    let few = if only.is_some() || words.is_none() { usize::MAX } else { FEW };

    if wanted(Kind::Commands) {
        let commands = ACTIONS.iter().filter(|action| action.id != ActionId::ShowCommands);
        let matches = commands
            .filter_map(|action| Some((place(t(action.name))?, Choice::Command(action, action.blocked_by(now)))));
        add(Kind::Commands, matches.collect(), few);
    }
    if wanted(Kind::Apps) && (words.is_some() || only.is_some()) {
        let matches = apps.iter().filter_map(|app| Some((place(&app.name)?, Choice::App(app.clone()))));
        add(Kind::Apps, matches.collect(), few);
    }
    if wanted(Kind::Pages) && (words.is_some() || only.is_some()) {
        let matches = SETTINGS_PAGES.iter().filter_map(|page| Some((place(page_name(page.code))?, Choice::Page(page))));
        add(Kind::Pages, matches.collect(), few);
    }
    if wanted(Kind::Files) {
        let best = files.first().and_then(|found| place(&found.item.name));
        groups.push((Kind::Files, best, files.iter().cloned().map(Choice::File).collect()));
    }
    // The group with the best match comes first, so an exact file name is above a half matching command.
    groups.sort_by_key(|(_, best, _)| Reverse(*best));
    let groups = groups.into_iter().filter(|(.., choices)| !choices.is_empty());
    groups
        .flat_map(|(kind, _, choices)| [Row::Title(kind)].into_iter().chain(choices.into_iter().map(Row::Choice)))
        .collect()
}

/// How well a name matches.
pub fn place(words: &Words, name: &str) -> Option<Place> {
    let small: String = name.chars().map(small_letter).collect();
    words.place(small.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use backend_core::items::Item;

    fn file(name: &str) -> Found {
        let item = Item {
            name: name.into(),
            kind: ItemKind::File,
            size: 1,
            modified: None,
            hidden: false,
            system: false,
            cloud_only: false,
        };
        Found { path: name.into(), item, rank: 0 }
    }

    fn app(name: &str) -> App {
        App { name: name.into(), launch_id: name.into() }
    }

    fn list(typed: &str, only: Option<Kind>, apps: &[App], files: &[Found]) -> Vec<String> {
        let rows = rows(Words::parse(typed).as_ref(), only, &Situation::default(), apps, files);
        rows.iter().map(|row| row.choice().map_or("-", Choice::name).to_owned()).collect()
    }

    #[test]
    fn exact_names_come_first_then_names_that_start_so() {
        let apps = ["A sound app", "Sound recorder"].map(app);
        assert_eq!(list("sound", None, &apps, &[]), ["-", "Sound", "-", "Sound recorder", "A sound app"]);
        // A file with exactly this name comes before a page that only starts with it.
        assert_eq!(list("mouse", None, &[], &[file("mouse.txt")]), ["-", "mouse.txt", "-", "Mouse and touchpad"]);
    }

    #[test]
    fn a_group_alone_shows_everything_in_it() {
        let apps: Vec<App> = (0..9).map(|number| app(&format!("zq{number}"))).collect();
        assert_eq!(list("zq", None, &apps, &[file("zq")]).len(), 2 + FEW + 1);
        assert_eq!(list("zq", Some(Kind::Apps), &apps, &[file("zq")]).len(), 1 + 9);
        assert_eq!(list("", Some(Kind::Pages), &apps, &[]).len(), 1 + SETTINGS_PAGES.len());
    }

    #[test]
    fn nothing_typed_lists_the_commands_and_those_that_can_run_come_first() {
        let rows = rows(None, None, &Situation::default(), &[app("x")], &[]);
        let commands: Vec<&Choice> = rows.iter().filter_map(Row::choice).collect();
        assert_eq!(commands.len(), ACTIONS.len() - 1);
        assert!(commands.is_sorted_by_key(|choice| choice.is_blocked()));
        assert!(commands[commands.len() - 1].is_blocked());
    }
}
