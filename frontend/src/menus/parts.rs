//! The small menus: how a folder is sorted and shown, New, tabs, drives, pins and what to do with dropped files.

use std::rc::Rc;

use backend_core::{
    actions::{ActionId, Situation},
    items::{ItemPath, SortBy},
    navigation::Place,
    settings::{ColumnId, ViewAs},
};
use gpui::{App, Window};

use super::{
    Shown,
    items::terminal,
    more::terminal_as_admin,
    rows::{Choice, Menu, Row},
    views::rule_row,
};
use crate::{
    app::{Arrive, Command},
    files::ShownColumn,
};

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
            Row {
                blocked: (shown.view_as != ViewAs::Rows).then_some("menus.why.only_list"),
                ..Row::sub("columns", "menus.view.beside", column_menu(&shown.columns))
            },
            act(ActionId::ShowDetails, "panel", "menus.view.details").checked(shown.details),
        ],
        vec![rule_row(shown)],
    ]);
    if shown.in_photos { for_photos(menu) } else { menu }
}

/// Shows and hides the columns beside the names.
pub fn column_menu(columns: &[ShownColumn]) -> Menu {
    let row = |column: &ShownColumn| {
        let icon = match column.id {
            ColumnId::Checksum => "tag",
            ColumnId::Git => "git",
            ColumnId::Type => "shapes",
            ColumnId::Date => "clock",
            ColumnId::Size => "ruler",
            ColumnId::Property(_) => "info",
        };
        let command = Command::ShowColumn(column.id.clone(), !column.is_visible);
        let id = Some(String::from(column.id.clone()).into());
        Row { id, name: Some(column.label.clone()), ..Row::ask(icon, "menus.view.beside", command) }
            .checked(column.is_visible)
    };
    Menu::new(vec![
        columns.iter().map(row).collect(),
        vec![
            Row::ask("plus", "menus.view.more_columns", Command::ChooseColumns),
            act(ActionId::FitColumns, "columns", "menus.view.fit_columns"),
        ],
    ])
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
pub fn tab_menu(is_pinned: bool, now: &Situation, run: Heard<ActionId>) -> Menu {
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
        vec![
            Row::action(ActionId::ReopenTab, "undo", "menus.tab.reopen", now),
            row(ActionId::CloseTab, "close", "menus.tab.close"),
        ],
    ])
}

/// For the name of the workspace in the title bar.
pub fn workspace_menu(now: &Situation) -> Menu {
    Menu::new(vec![
        vec![Row::action(ActionId::ShowCommands, "search", "menus.workspace.switch", now)],
        vec![
            Row::action(ActionId::RenameWorkspace, "edit", "menus.workspace.rename", now),
            Row::action(ActionId::RemoveWorkspace, "close", "menus.workspace.remove", now),
        ],
    ])
}

pub fn drive_menu(root: &ItemPath) -> Menu {
    // Without its shortcut, which is for what is selected in the files.
    let about = Row::ask("info", "menus.properties", Command::ShowProperties(vec![root.clone()]));
    Menu::new(vec![going(root), vec![terminal(root, None), terminal_as_admin(root)], vec![about]])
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
pub fn pin_menu(folder: &ItemPath, at: usize, count: usize, move_to: Heard<usize>, groups: Menu) -> Menu {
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
            Row::sub("folder", "menus.pin.group", groups),
        ],
        vec![Row::ask("unpin", "menus.unpin", Command::Unpin(folder.clone()))],
    ])
}

/// What somebody wants with a group of pins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Grouping {
    /// A name has to be asked for.
    Name,
    In(String),
    Out,
}

/// The groups a pin can be in. `own` is the one it is in now.
pub fn groups(all: Vec<String>, own: Option<String>, heard: Heard<Grouping>) -> Menu {
    let row = |wants: Grouping, icon, label| {
        let heard = heard.clone();
        Row::run(icon, label, move |window, cx| heard(wants.clone(), window, cx))
    };
    let known = all.into_iter().map(|group| {
        let is_own = own.as_ref() == Some(&group);
        let name = Some(group.clone().into());
        Row { name, ..row(Grouping::In(group), "folder", "menus.pin.group") }.checked(is_own)
    });
    Menu::new(vec![
        known.collect(),
        vec![row(Grouping::Name, "plus", "menus.pin.new_group")],
        if own.is_some() { vec![row(Grouping::Out, "close", "menus.pin.no_group")] } else { Vec::new() },
    ])
}

/// The menu on the title of a group.
pub fn pin_group_menu(heard: Heard<Grouping>) -> Menu {
    let row = |wants: Grouping, icon, label| {
        let heard = heard.clone();
        Row::run(icon, label, move |window, cx| heard(wants.clone(), window, cx))
    };
    Menu::new(vec![vec![
        row(Grouping::Name, "edit", "menus.pin.rename_group"),
        row(Grouping::Out, "close", "menus.pin.end_group"),
    ]])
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
