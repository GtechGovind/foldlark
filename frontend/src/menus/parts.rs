//! The small menus: how a folder is sorted and shown, New, tabs, drives, pins and what to do with dropped files.

use std::rc::Rc;

use backend_core::{
    actions::{ActionId, Situation},
    items::{ItemPath, SortBy},
    navigation::Place,
    settings::ViewAs,
};
use backend_engine::shell::Verb;
use gpui::{App, Window};

use super::{
    Shown,
    items::terminals,
    rows::{Choice, Menu, Row},
    views::rule_row,
};
use crate::app::{Arrive, Command};

/// Hears what was chosen in a menu.
pub type Heard<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;

/// What the right mouse button did with the files it dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dropped {
    Copy,
    Move,
    Link,
}

pub fn sort_menu(shown: &Shown) -> Menu {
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
    let menu = Menu::new(vec![
        vec![
            by(SortBy::Name, ActionId::SortByName, "sort-name", "menus.sort.name"),
            by(SortBy::Date, ActionId::SortByDate, "clock", "menus.sort.date"),
            by(SortBy::Type, ActionId::SortByType, "shapes", "menus.sort.type"),
            by(SortBy::Size, ActionId::SortBySize, "ruler", "menus.sort.size"),
        ],
        vec![direction(!shown.order.descending, "up", up), direction(shown.order.descending, "down", down)],
        vec![act(ActionId::FoldersFirst, "folder", "menus.sort.folders_first").checked(shown.order.folders_first)],
        vec![Row::sub("shelf", "menus.group", group_menu(shown))],
    ]);
    if shown.in_photos { for_photos(menu) } else { menu }
}

/// Photos come from many folders, so what belongs to one folder is not offered.
fn for_photos(menu: Menu) -> Menu {
    let now = Situation { in_list: true, ..Situation::default() };
    let is_for_one_folder = |row: &Row| row.shortcut.is_some_and(|id| id.action().blocked_by(&now).is_some());
    let kept = |row: Row| match row.sub {
        Some(sub) => {
            Some(for_photos(sub)).filter(|sub| !sub.groups.is_empty()).map(|sub| Row { sub: Some(sub), ..row })
        }
        None => (!is_for_one_folder(&row)).then_some(row),
    };
    Menu::new(menu.groups.into_iter().map(|group| group.into_iter().filter_map(kept).collect()).collect())
}

/// Choosing the one that is on again ends it.
fn group_menu(shown: &Shown) -> Menu {
    let by = |by, id, icon, label| act(id, icon, label).checked(shown.group == Some(by));
    let fold = Row {
        blocked: shown.group.is_none().then_some(""),
        ..act(ActionId::FoldGroups, "chevron-down", "menus.fold_groups")
    };
    Menu::new(vec![
        vec![
            by(SortBy::Date, ActionId::GroupByDate, "calendar", "menus.sort.date"),
            by(SortBy::Type, ActionId::GroupByType, "shapes", "menus.sort.type"),
            by(SortBy::Size, ActionId::GroupBySize, "ruler", "menus.sort.size"),
            by(SortBy::Name, ActionId::GroupByName, "sort-name", "menus.sort.name"),
        ],
        vec![fold],
    ])
}

pub fn view_menu(shown: &Shown) -> Menu {
    let menu = Menu::new(vec![
        vec![
            act(ActionId::ViewDetails, "list", "menus.view.list").checked(shown.view_as == ViewAs::Rows),
            act(ActionId::ViewNames, "columns", "menus.view.names").checked(shown.view_as == ViewAs::Names),
            act(ActionId::ViewIcons, "grid", "menus.view.icons").checked(shown.view_as == ViewAs::Icons),
            act(ActionId::ViewTiles, "storage", "menus.view.tiles").checked(shown.view_as == ViewAs::Tiles),
            act(ActionId::ViewColumns, "panel", "menus.view.columns").checked(shown.view_as == ViewAs::Columns),
        ],
        vec![act(ActionId::ViewFlat, "folder-open", "menus.view.flat").checked(shown.is_flat)],
        vec![
            act(ActionId::LargerIcons, "zoom-in", "menus.view.larger"),
            act(ActionId::SmallerIcons, "zoom-out", "menus.view.smaller"),
        ],
        vec![
            act(ActionId::ShowChecksums, "tag", "menus.view.checksums").checked(shown.checksums),
            act(ActionId::ShowDetails, "panel", "menus.view.details").checked(shown.details),
        ],
        vec![rule_row(shown)],
    ]);
    if shown.in_photos { for_photos(menu) } else { menu }
}

/// How a folder is sorted, grouped and shown, for a button above the files.
pub fn arrange_menu(shown: &Shown) -> Menu {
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
        Row { shortcut: Some(id), ..Row::run(icon, label, move |window, cx| run(id, window, cx)) }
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

pub fn drive_menu(root: &ItemPath) -> Menu {
    // Only Windows knows how to look after a whole drive.
    let about = Row::new("info", "menus.properties", Choice::Verb(root.clone(), Verb::Properties));
    Menu::new(vec![going(root), terminals(root, None), vec![about]])
}

pub fn server_menu(name: &str) -> Menu {
    let open = |then| Command::OpenServer { name: name.to_owned(), then };
    Menu::new(vec![
        vec![
            Row::ask("folder", "menus.open", open(Arrive::Here)),
            Row::ask("tab", "menus.open_in_new_tab", open(Arrive::InNewTab)),
        ],
        vec![
            Row::ask("edit", "menus.server.change", Command::EditServer(Some(name.to_owned()))),
            Row::ask("close", "menus.server.remove", Command::RemoveServer(name.to_owned())),
        ],
    ])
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

pub fn drop_menu(run: Heard<Dropped>, can_move: bool, can_link: bool) -> Menu {
    let row = |how, icon, label| {
        let run = run.clone();
        Row::run(icon, label, move |window, cx| run(how, window, cx))
    };
    Menu::new(vec![
        [
            Some(row(Dropped::Copy, "copy", "menus.drop.copy")),
            can_move.then(|| row(Dropped::Move, "move", "menus.drop.move")),
            can_link.then(|| row(Dropped::Link, "link", "menus.drop.link")),
        ]
        .into_iter()
        .flatten()
        .collect(),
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
pub fn act(id: ActionId, icon: &'static str, label: &'static str) -> Row {
    Row::action(id, icon, label, &Situation { in_folder: true, ..Situation::default() })
}
