//! The menus for files, folders, the empty part of a folder, the Recycle Bin and Home.

use backend_core::{
    actions::{ActionId, Situation},
    items::ItemPath,
    navigation::Place,
};
use backend_engine::shell::{App as OtherApp, Verb};
use gpui::SharedString;

use super::{
    Shown,
    parts::{sort_menu, view_menu},
    rows::{Choice, Menu, Row},
    work::copy_paths,
};
use crate::{app::Command, files::words::Kind as FileKind};

/// More would only be hard to choose from. Windows' own chooser has the rest.
const MOST_APPS: usize = 6;

/// What Windows says about the one item of a menu.
pub struct Kind {
    pub folder: bool,
    pub verbs: Vec<Verb>,
}

/// The menu for `items`, or for the place itself when there are none.
/// Without a `kind`, one item can be a file or a folder.
pub fn menu(items: &[ItemPath], place: &Place, now: &Situation, shown: Shown, kind: Option<&Kind>) -> Menu {
    match (place, items) {
        (Place::Folder(folder), []) => empty_space(folder, now, shown),
        (Place::Folder(folder), _) => in_folder(Some(folder), items, now, kind),
        (Place::Photos, []) => Menu::new(vec![
            vec![Row::action(ActionId::ImportPhotos, "download", "action.import_photos", now)],
            vec![
                Row::sub("sort", "menus.sort", sort_menu(shown)),
                Row::sub("grid", "menus.view", view_menu(shown)),
                Row::action(ActionId::SelectAll, "check", "menus.select_all", now),
                Row::action(ActionId::Refresh, "refresh", "menus.refresh", now),
            ],
        ]),
        (Place::Photos, _) => in_folder(None, items, now, kind),
        (Place::RecycleBin, []) => Menu::new(vec![
            vec![
                Row::action(ActionId::SelectAll, "check", "menus.select_all", now),
                Row::action(ActionId::Refresh, "refresh", "menus.refresh", now),
            ],
            vec![Row::action(ActionId::EmptyRecycleBin, "trash", "menus.empty_recycle_bin", now).danger()],
        ]),
        (Place::RecycleBin, _) => Menu::new(vec![
            vec![Row::action(ActionId::RestoreFromBin, "undo", "menus.restore", now)],
            vec![Row::action(ActionId::DeleteForever, "trash", "menus.delete_forever", now).danger()],
        ]),
        (Place::Settings | Place::Import, _) | (Place::Home, []) => Menu::default(),
        (Place::Home, [first, ..]) => on_home(first, items, kind),
    }
}

fn empty_space(folder: &ItemPath, now: &Situation, shown: Shown) -> Menu {
    Menu::new(vec![
        vec![
            Row::action(ActionId::NewFolder, "folder-plus", "menus.new_folder", now),
            Row::action(ActionId::NewFile, "file-plus", "menus.new_file", now),
        ],
        vec![
            Row::action(ActionId::Paste, "paste", "menus.paste", now),
            Row::action(ActionId::Undo, "undo", "menus.undo", now),
        ],
        vec![
            Row::sub("sort", "menus.sort", sort_menu(shown)),
            Row::sub("grid", "menus.view", view_menu(shown)),
            Row::action(ActionId::ShowHidden, "eye", "menus.show_hidden", now).checked(shown.hidden),
            Row::action(ActionId::Refresh, "refresh", "menus.refresh", now),
        ],
        [vec![editor(now)], terminals(folder, Some(ActionId::OpenTerminal))].concat(),
        vec![copy_folder_path(folder), show_in_explorer(folder), properties(folder)],
    ])
}

/// `folder` is the open one. Without it, the items come from many.
fn in_folder(folder: Option<&ItemPath>, items: &[ItemPath], now: &Situation, kind: Option<&Kind>) -> Menu {
    let open = Row::action(ActionId::Open, open_icon(items, kind), "menus.open", now);
    let mut open =
        opening(items, kind, open, || Row::action(ActionId::OpenInNewTab, "tab", "menus.open_in_new_tab", now));
    open.push(Row::action(ActionId::Preview, "eye", "menus.preview", now));
    if let ([item], None) = (items, folder) {
        open.push(Row::ask("up", "menus.show_in_folder", Command::Reveal(item.clone())));
    }
    if is_folder(items, kind) {
        open.push(Row::action(ActionId::Pin, "pin", "menus.pin", now));
    }
    let other_pane = if now.is_split {
        vec![
            Row::action(ActionId::CopyToOtherPane, "split", "menus.copy_to_other_pane", now),
            Row::action(ActionId::MoveToOtherPane, "move", "menus.move_to_other_pane", now),
        ]
    } else {
        Vec::new()
    };
    let copy_path = Row::action(ActionId::CopyPath, "link", "menus.copy_path", now);
    let more = [verbs(items, kind), vec![copy_path]].concat();
    // In a selected folder, otherwise in the open one like the shortcut.
    let terminal = match (items, folder) {
        ([inner], _) if is_folder(items, kind) => terminals(inner, None),
        (_, None) => Vec::new(),
        (_, Some(folder)) => terminals(folder, Some(ActionId::OpenTerminal)),
    };
    // An editor shows only signs for a picture or a program.
    let is_text = |item: &ItemPath| {
        let ending = item.extension().unwrap_or_default().to_string_lossy();
        matches!(FileKind::of_ending(&ending), FileKind::Text | FileKind::Code | FileKind::Other)
    };
    let can_edit = is_folder(items, kind) || items.iter().all(is_text);
    let terminal = [if can_edit { vec![editor(now)] } else { Vec::new() }, terminal].concat();
    let tiles = vec![
        Row::action(ActionId::Cut, "cut", "menus.cut", now),
        Row::action(ActionId::Copy, "copy", "menus.copy", now),
        Row::action(ActionId::Rename, "edit", "menus.rename", now),
        Row::action(ActionId::Delete, "trash", "menus.delete", now),
    ];
    Menu { tiles, ..Menu::new(vec![open, other_pane, more, terminal, about(items)]) }
}

/// These items are not the selection of a folder, so each command names them.
fn on_home(first: &ItemPath, items: &[ItemPath], kind: Option<&Kind>) -> Menu {
    let open = Row {
        shortcut: Some(ActionId::Open),
        ..Row::ask(open_icon(items, kind), "menus.open", Command::Open(items.to_vec()))
    };
    let mut open = opening(items, kind, open, || {
        Row::ask("tab", "menus.open_in_new_tab", Command::GoInNewTab(Place::Folder(first.clone())))
    });
    if items.len() == 1 {
        open.push(Row::ask("up", "menus.show_in_folder", Command::Reveal(first.clone())));
    }
    let paths = items.to_vec();
    let copy_path = Row::run("link", "menus.copy_path", move |_, cx| copy_paths(&paths, cx));
    let more = [verbs(items, kind), vec![copy_path]].concat();
    let terminal = if is_folder(items, kind) { terminals(first, None) } else { Vec::new() };
    Menu::new(vec![open, more, terminal, about(items)])
}

/// What "Open with" shows.
pub enum Apps {
    Looking,
    /// The apps for a file, and verbs that came too late for the main menu.
    Found(Vec<OtherApp>, Vec<Verb>),
    /// The item turned out to be a folder.
    NotForFolders,
}

pub fn apps_menu(apps: Apps, file: &ItemPath) -> Menu {
    let (apps, late) = match apps {
        Apps::Looking => return Menu::new(vec![vec![Row::note("menus.looking_for_apps")]]),
        Apps::NotForFolders => return Menu::new(vec![vec![Row::note("menus.folder_opens_here")]]),
        Apps::Found(apps, late) => (apps, late),
    };
    let app = |app: OtherApp| Row {
        name: Some(SharedString::from(app.name.clone())),
        ..Row::new("app", "menus.app", Choice::OpenWith(file.clone(), app))
    };
    Menu::new(vec![
        apps.into_iter().take(MOST_APPS).map(app).chain(late.into_iter().map(|verb| verb_row(file, verb))).collect(),
        vec![Row::new("grid", "menus.choose_app", Choice::ChooseApp(file.clone()))],
    ])
}

/// Open, and what else opens one item: a tab for a folder, another app for a file.
fn opening(items: &[ItemPath], kind: Option<&Kind>, open: Row, new_tab: impl Fn() -> Row) -> Vec<Row> {
    let mut rows = vec![open];
    if is_folder(items, kind) {
        rows.push(new_tab());
    } else if let [file] = items {
        rows.push(Row::new("grid", "menus.open_with", Choice::ChooseApp(file.clone())));
    }
    rows
}

pub fn terminals(folder: &ItemPath, shortcut: Option<ActionId>) -> Vec<Row> {
    let open = |as_admin| Command::OpenTerminal { folder: folder.clone(), as_admin };
    vec![
        Row { shortcut, ..Row::ask("terminal", "menus.open_terminal", open(false)) },
        Row::ask("shield", "menus.open_terminal_as_admin", open(true)),
    ]
}

fn editor(now: &Situation) -> Row {
    Row::action(ActionId::OpenInEditor, "code", "menus.open_in_editor", now)
}

/// What Windows itself offers for one item.
fn verbs(items: &[ItemPath], kind: Option<&Kind>) -> Vec<Row> {
    match (items, kind) {
        ([item], Some(kind)) => kind.verbs.iter().map(|verb| verb_row(item, *verb)).collect(),
        _ => Vec::new(),
    }
}

fn verb_row(item: &ItemPath, verb: Verb) -> Row {
    let (icon, label) = match verb {
        Verb::Edit => (Some("edit"), "menus.verb.edit"),
        Verb::Print => (None, "menus.verb.print"),
        Verb::Play => (Some("play"), "menus.verb.play"),
        Verb::SetAsWallpaper => (Some("image"), "menus.verb.wallpaper"),
        Verb::PinToHome => (Some("pin"), "menus.verb.pin_to_home"),
        Verb::Properties => (Some("info"), "menus.properties"),
    };
    Row { icon, ..Row::new("", label, Choice::Verb(item.clone(), verb)) }
}

fn open_icon(items: &[ItemPath], kind: Option<&Kind>) -> &'static str {
    if is_folder(items, kind) { "folder" } else { "window" }
}

fn is_folder(items: &[ItemPath], kind: Option<&Kind>) -> bool {
    items.len() == 1 && kind.is_some_and(|kind| kind.folder)
}

fn about(items: &[ItemPath]) -> Vec<Row> {
    let [item] = items else { return Vec::new() };
    vec![show_in_explorer(item), properties(item)]
}

fn show_in_explorer(place: &ItemPath) -> Row {
    Row::new("window", "menus.show_in_explorer", Choice::ShowInExplorer(place.clone()))
}

fn copy_folder_path(folder: &ItemPath) -> Row {
    let folder = folder.clone();
    Row::run("link", "menus.copy_path", move |_, cx| copy_paths(std::slice::from_ref(&folder), cx))
}

pub fn properties(item: &ItemPath) -> Row {
    Row {
        shortcut: Some(ActionId::ShowProperties),
        ..Row::new("info", "menus.properties", Choice::Verb(item.clone(), Verb::Properties))
    }
}
