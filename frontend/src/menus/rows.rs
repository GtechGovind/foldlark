//! What a menu is made of, and which of its rows are greyed out. Nothing is drawn here.

use std::rc::Rc;

use backend_core::{
    actions::{ActionId, Needs, Situation},
    items::ItemPath,
};
use backend_engine::shell::{App as OtherApp, Verb};
use gpui::{App, Pixels, SharedString, Window};

use super::place::WIDTH;
use crate::app::Command;

/// Buttons side by side at the top, and below them the rows, in groups with a line between them.
#[derive(Clone, Default)]
pub struct Menu {
    pub tiles: Vec<Row>,
    pub groups: Vec<Vec<Row>>,
    /// Set when it opens, once the words are known.
    pub width: Pixels,
}

/// One row. Texts are keys from the language file.
#[derive(Clone)]
pub struct Row {
    pub icon: Option<&'static str>,
    pub label: &'static str,
    /// Shown instead of the label, for what has a name of its own, such as an app.
    pub name: Option<SharedString>,
    /// The action whose keys are shown at the right.
    pub shortcut: Option<ActionId>,
    /// Why it cannot be chosen now.
    pub blocked: Option<&'static str>,
    pub danger: bool,
    /// `None` when it is not something that is on or off.
    pub checked: Option<bool>,
    /// Opens beside the row.
    pub sub: Option<Menu>,
    pub choice: Choice,
}

/// Work of the screen that opened the menu.
pub type Work = Rc<dyn Fn(&mut Window, &mut App)>;

/// What choosing a row does.
#[derive(Clone)]
pub enum Choice {
    Ask(Command),
    Do(Work),
    Verb(ItemPath, Verb),
    ShowInExplorer(ItemPath),
    /// Opens the list of apps beside the row, or Windows' chooser when there is no list.
    ChooseApp(ItemPath),
    OpenWith(ItemPath, OtherApp),
    /// Only a note, or a row that is as the user wants it already.
    Nothing,
}

impl Menu {
    /// Leaves out empty groups.
    pub fn new(groups: Vec<Vec<Row>>) -> Self {
        let groups = groups.into_iter().filter(|group| !group.is_empty()).collect();
        Self { tiles: Vec::new(), groups, width: WIDTH }
    }

    /// The tiles and then the rows, in the order they are counted in.
    pub fn all(&self) -> impl Iterator<Item = &Row> {
        self.tiles.iter().chain(self.groups.iter().flatten())
    }

    pub fn row(&self, at: usize) -> Option<&Row> {
        self.all().nth(at)
    }

    pub fn is_empty(&self) -> bool {
        self.all().next().is_none()
    }

    /// Shows the apps for a file beside "Open with".
    pub fn set_apps(&mut self, apps: Menu) {
        let mut rows = self.groups.iter_mut().flatten();
        if let Some(row) = rows.find(|row| matches!(row.choice, Choice::ChooseApp(_))) {
            row.sub = Some(apps);
        }
    }
}

impl Row {
    pub fn new(icon: &'static str, label: &'static str, choice: Choice) -> Self {
        Self {
            icon: Some(icon),
            label,
            name: None,
            shortcut: None,
            blocked: None,
            danger: false,
            checked: None,
            sub: None,
            choice,
        }
    }

    pub fn ask(icon: &'static str, label: &'static str, command: Command) -> Self {
        Self::new(icon, label, Choice::Ask(command))
    }

    /// The same as pressing the shortcut of `id`, greyed out when that would do nothing.
    pub fn action(id: ActionId, icon: &'static str, label: &'static str, now: &Situation) -> Self {
        let action = id.action();
        Self {
            shortcut: Some(id),
            blocked: action.blocked_by(now).map(reason),
            ..Self::ask(icon, label, Command::Action(id))
        }
    }

    pub fn run(icon: &'static str, label: &'static str, work: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self::new(icon, label, Choice::Do(Rc::new(work)))
    }

    /// Opens another menu beside it.
    pub fn sub(icon: &'static str, label: &'static str, menu: Menu) -> Self {
        Self { sub: Some(menu), ..Self::new(icon, label, Choice::Nothing) }
    }

    /// A line to read, not to choose.
    pub fn note(label: &'static str) -> Self {
        Self { icon: None, blocked: Some(""), ..Self::new("", label, Choice::Nothing) }
    }

    pub fn checked(self, is_on: bool) -> Self {
        Self { checked: Some(is_on), ..self }
    }

    pub fn danger(self) -> Self {
        Self { danger: true, ..self }
    }
}

fn reason(need: Needs) -> &'static str {
    match need {
        Needs::Selection => "menus.why.nothing_selected",
        Needs::OneItem => "menus.why.not_one_selected",
        Needs::Folder | Needs::FilesHere => "menus.why.not_in_folder",
        Needs::Clipboard => "menus.why.nothing_to_paste",
        Needs::OtherPane | Needs::OtherFolder => "menus.why.other_pane",
        Needs::Undo => "menus.why.nothing_to_undo",
        _ => "menus.why.not_here",
    }
}
