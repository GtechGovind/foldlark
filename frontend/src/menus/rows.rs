//! What a menu is made of, and which of its rows are greyed out. Nothing is drawn here.

use std::{path::PathBuf, rc::Rc, sync::Arc};

use backend_core::{
    actions::{ActionId, Needs, Situation},
    items::ItemPath,
};
use backend_engine::{
    menus::{Choice as OtherChoice, Target},
    shell::{App as OtherApp, Verb},
};
use gpui::{App, Pixels, RenderImage, Rgba, SharedString, Window};

use super::{draw::name, place::WIDTH};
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
    /// The icon of another program, in place of ours.
    pub picture: Option<Arc<RenderImage>>,
    pub label: &'static str,
    /// What a row of another program is remembered by. Ours have their label.
    pub id: Option<SharedString>,
    /// Shown instead of the label, for what has a name of its own, such as an app.
    pub name: Option<SharedString>,
    /// The action whose keys are shown at the right.
    pub shortcut: Option<ActionId>,
    /// Why it cannot be chosen now.
    pub blocked: Option<&'static str>,
    pub danger: bool,
    /// Of the icon. `None` is the colour of the text.
    pub color: Option<Rgba>,
    /// `None` when it is not something that is on or off.
    pub checked: Option<bool>,
    /// Opens beside the row.
    pub sub: Option<Menu>,
    /// In how many open lists of the same menu it is.
    pub inside: u8,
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
    /// Something that another program added.
    Other(Rc<Target>, OtherChoice),
    /// Sends files to a place of Windows' "Send to".
    SendTo(Rc<[ItemPath]>, PathBuf),
    /// Only a note, or a row that is as the user wants it already.
    Nothing,
}

impl Menu {
    /// Leaves out empty groups.
    pub fn new(groups: Vec<Vec<Row>>) -> Self {
        let groups = groups.into_iter().filter(|group| !group.is_empty()).collect();
        Self { tiles: Vec::new(), groups, width: WIDTH }
    }

    pub fn all_mut(&mut self) -> impl Iterator<Item = &mut Row> {
        self.tiles.iter_mut().chain(self.groups.iter_mut().flatten())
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
        self.set_beside(|row| matches!(row.choice, Choice::ChooseApp(_)), apps);
    }

    /// Gives the first row that `is_it` another menu beside it.
    pub fn set_beside(&mut self, is_it: impl Fn(&Row) -> bool, menu: Menu) {
        if let Some(row) = self.groups.iter_mut().flatten().find(|row| is_it(row)) {
            row.sub = Some(menu);
        }
    }

    /// Only one menu fits beside another, so a list inside one that opens beside unfolds below its own row.
    /// `names` are those that are open. This can be done again after a change.
    pub fn unfold(&mut self, names: &[SharedString]) {
        for menu in self.all_mut().filter_map(|row| row.sub.as_mut()) {
            for group in &mut menu.groups {
                group.retain(|row| row.inside == 0);
                *group = unfolded(std::mem::take(group), 0, names);
            }
        }
    }

    /// Whether the list of this row is open below it.
    pub fn is_unfolded(&self, at: usize) -> bool {
        self.row(at).zip(self.row(at + 1)).is_some_and(|(row, next)| next.inside > row.inside)
    }

    /// The icons of other programs, also in the menus beside.
    pub fn take_pictures(&mut self) -> Vec<Arc<RenderImage>> {
        self.all_mut()
            .flat_map(|row| {
                let beside = row.sub.as_mut().map(Self::take_pictures).unwrap_or_default();
                row.picture.take().into_iter().chain(beside)
            })
            .collect()
    }
}

fn unfolded(rows: Vec<Row>, inside: u8, names: &[SharedString]) -> Vec<Row> {
    let mut all = Vec::new();
    for row in rows {
        let below = row.sub.as_ref().filter(|_| names.contains(&name(&row))).map(|menu| menu.groups.concat());
        all.push(Row { inside, ..row });
        all.extend(unfolded(below.unwrap_or_default(), inside + 1, names));
    }
    all
}

impl Row {
    pub fn new(icon: &'static str, label: &'static str, choice: Choice) -> Self {
        Self {
            icon: Some(icon),
            picture: None,
            label,
            id: None,
            name: None,
            shortcut: None,
            blocked: None,
            danger: false,
            color: None,
            checked: None,
            sub: None,
            inside: 0,
            choice,
        }
    }

    /// What the user's changes of the menu call this row.
    pub fn id(&self) -> &str {
        self.id.as_deref().unwrap_or(self.label)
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

pub fn reason(need: Needs) -> &'static str {
    match need {
        Needs::Selection => "menus.why.nothing_selected",
        Needs::OneItem => "menus.why.not_one_selected",
        Needs::Folder | Needs::FilesHere => "menus.why.not_in_folder",
        Needs::OnThisPc => "menus.why.on_a_server",
        Needs::Clipboard => "menus.why.nothing_to_paste",
        Needs::Content => "menus.why.nothing_copied",
        Needs::OtherPane | Needs::OtherFolder => "menus.why.other_pane",
        Needs::Two => "menus.why.not_two",
        Needs::Undo => "menus.why.nothing_to_undo",
        Needs::ClosedTab => "menus.why.no_closed_tab",
        Needs::OnDisk => "menus.why.in_archive",
        Needs::CanChange => "menus.why.read_only",
        _ => "menus.why.not_here",
    }
}
