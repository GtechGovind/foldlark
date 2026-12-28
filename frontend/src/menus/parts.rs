//! The small menus: how a folder is sorted and shown, New, tabs, drives, pins and what to do with dropped files.

use std::rc::Rc;

use backend_core::{
    actions::{ActionId, Situation},
    items::{ItemPath, SortBy},
    navigation::{Place, Tool},
};
use backend_engine::drive_tools::{DriveTool, can_format};
use gpui::{App, Window};

use super::{
    Shown,
    items::{properties, terminals},
    rows::{Choice, Menu, Row},
};
use crate::app::Command;

/// Hears what was chosen in a menu.
pub type Heard<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;

/// What the right mouse button did with the files it dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dropped {
    Copy,
    Move,
}

pub fn sort_menu(shown: Shown) -> Menu {
    let now = shown.order.by;
    let by = |by, id, icon, label| match by == now {
        // Choosing the same column again would turn the order around.
        true => Row::new(icon, label, Choice::Nothing).checked(true),
        false => act(id, icon, label).checked(false),
    };
    let (up, down, turn) = match now {
        SortBy::Name => ("menus.sort.a_first", "menus.sort.z_first", ActionId::SortByName),
        SortBy::Date => ("menus.sort.oldest_first", "menus.sort.newest_first", ActionId::SortByDate),
        SortBy::Type => ("menus.sort.a_first", "menus.sort.z_first", ActionId::SortByType),
        SortBy::Size => ("menus.sort.smallest_first", "menus.sort.largest_first", ActionId::SortBySize),
    };
    let direction = |is_on, icon, label| match is_on {
        true => Row::new(icon, label, Choice::Nothing).checked(true),
        false => act(turn, icon, label).checked(false),
    };
    Menu::new(vec![
        vec![
            by(SortBy::Name, ActionId::SortByName, "sort-name", "menus.sort.name"),
            by(SortBy::Date, ActionId::SortByDate, "clock", "menus.sort.date"),
            by(SortBy::Type, ActionId::SortByType, "shapes", "menus.sort.type"),
            by(SortBy::Size, ActionId::SortBySize, "ruler", "menus.sort.size"),
        ],
        vec![direction(!shown.order.descending, "up", up), direction(shown.order.descending, "down", down)],
        vec![act(ActionId::GroupByDate, "calendar", "menus.group_by_date").checked(shown.is_grouped)],
    ])
}

pub fn view_menu(shown: Shown) -> Menu {
    Menu::new(vec![
        vec![
            act(ActionId::ViewDetails, "list", "menus.view.list").checked(!shown.icons),
            act(ActionId::ViewIcons, "grid", "menus.view.icons").checked(shown.icons),
        ],
        vec![
            act(ActionId::LargerIcons, "zoom-in", "menus.view.larger"),
            act(ActionId::SmallerIcons, "zoom-out", "menus.view.smaller"),
        ],
        vec![act(ActionId::ShowDetails, "panel", "menus.view.details").checked(shown.details)],
    ])
}

/// How a folder is sorted, grouped and shown, for a button above the files.
pub fn arrange_menu(shown: Shown) -> Menu {
    let mut menu = sort_menu(shown);
    menu.groups.push(vec![Row::sub("grid", "menus.view", view_menu(shown))]);
    menu
}

pub fn new_menu() -> Menu {
    Menu::new(vec![vec![
        act(ActionId::NewFolder, "folder-plus", "menus.new.folder"),
        act(ActionId::NewFile, "file-plus", "menus.new.file"),
    ]])
}

/// `run` hears which action of this tab was chosen.
pub fn tab_menu(is_pinned: bool, run: Heard<ActionId>) -> Menu {
    let row = |id: ActionId, icon, label| {
        let run = run.clone();
        Row { shortcut: id.action().shortcut, ..Row::run(icon, label, move |window, cx| run(id, window, cx)) }
    };
    let (icon, pin) = if is_pinned { ("unpin", "menus.tab.unpin") } else { ("pin", "menus.tab.pin") };
    Menu::new(vec![
        vec![
            row(ActionId::DuplicateTab, "copy", "menus.tab.duplicate"),
            row(ActionId::PinTab, icon, pin),
            row(ActionId::MoveTabToWindow, "window", "menus.tab.to_window"),
        ],
        vec![row(ActionId::CloseTab, "close", "menus.tab.close")],
    ])
}

/// How a drive can be taken away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leaves {
    Never,
    Ejects,
    /// A network folder with a letter.
    Disconnects,
}

/// What can be done with a drive besides opening it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tools {
    None,
    /// A drive of this PC that files can be written to.
    All,
    /// The same, and BitLocker protects it.
    AllAndLock,
    /// It is locked, and nothing else works before it is unlocked.
    Unlock,
}

/// The tools of Windows for a drive with files. Each one asks in a window of its own before it changes anything.
fn drive_tools(root: &ItemPath, tools: Tools) -> Vec<Row> {
    let unlock = || Row::ask("lock", "menus.drive.unlock", Command::UnlockDrive(root.clone()));
    let manage = || Row::ask("shield", "menus.drive.bitlocker", Command::DriveTool(root.clone(), DriveTool::BitLocker));
    match tools {
        Tools::None => return Vec::new(),
        Tools::Unlock => return vec![unlock(), manage()],
        Tools::All | Tools::AllAndLock => {}
    }
    let row = |tool, icon, label| Row::ask(icon, label, Command::DriveTool(root.clone(), tool));
    let letter = root.to_str().and_then(|root| root.chars().next());
    let mut rows = vec![
        Row::ask("storage", "menus.drive.space", Command::Go(Place::Tool(Tool::Space(letter)))),
        row(DriveTool::Clean, "trash", "menus.drive.clean"),
        row(DriveTool::Optimise, "refresh", "menus.drive.optimise"),
        row(DriveTool::Check, "check-circle", "menus.drive.check"),
        manage(),
    ];
    if can_format(root) {
        // Never the drive Windows runs from, as with formatting.
        if tools == Tools::AllAndLock {
            rows.push(Row::ask("lock", "menus.drive.lock", Command::LockDrive(root.clone())));
        }
        rows.push(row(DriveTool::Format, "warning", "menus.drive.format").danger());
    }
    rows
}

pub fn drive_menu(root: &ItemPath, leaves: Leaves, tools: Tools) -> Menu {
    let leave = match leaves {
        Leaves::Never => None,
        Leaves::Ejects => Some(Row::ask("eject", "menus.eject", Command::Eject(root.clone()))),
        Leaves::Disconnects => {
            let command = Command::Disconnect { root: root.clone(), force: false };
            Some(Row::ask("unplugged", "menus.disconnect", command))
        }
    };
    let tools = drive_tools(root, tools);
    let leave = leave.into_iter().collect();
    Menu::new(vec![going(root), terminals(root, None), leave, tools, vec![properties(root)]])
}

/// `move_to` hears the new place of the pin that is at `at` now.
pub fn pin_menu(folder: &ItemPath, at: usize, count: usize, move_to: Heard<usize>) -> Menu {
    let row = |to: Option<usize>, icon, label| {
        let move_to = move_to.clone();
        let work = move |window: &mut Window, cx: &mut App| {
            if let Some(to) = to {
                move_to(to, window, cx);
            }
        };
        Row { blocked: to.is_none().then_some(""), ..Row::run(icon, label, work) }
    };
    Menu::new(vec![
        going(folder),
        vec![
            row(at.checked_sub(1), "up", "menus.move_up"),
            row(Some(at + 1).filter(|next| *next < count), "down", "menus.move_down"),
        ],
        vec![Row::ask("unpin", "menus.unpin", Command::Unpin(folder.clone()))],
    ])
}

pub fn drop_menu(run: Heard<Dropped>) -> Menu {
    let row = |how, icon, label| {
        let run = run.clone();
        Row::run(icon, label, move |window, cx| run(how, window, cx))
    };
    Menu::new(vec![
        vec![row(Dropped::Copy, "copy", "menus.drop.copy"), row(Dropped::Move, "move", "menus.drop.move")],
        vec![Row::new("close", "menus.drop.cancel", Choice::Nothing)],
    ])
}

fn going(folder: &ItemPath) -> Vec<Row> {
    let place = Place::Folder(folder.clone());
    vec![
        Row::ask("folder", "menus.open", Command::Go(place.clone())),
        Row::ask("tab", "menus.open_in_new_tab", Command::GoInNewTab(place)),
    ]
}

/// An action that is possible in every folder.
fn act(id: ActionId, icon: &'static str, label: &'static str) -> Row {
    Row::action(id, icon, label, &Situation { in_folder: true, ..Situation::default() })
}
