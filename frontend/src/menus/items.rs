//! The menus for files, folders, the empty part of a folder, the Recycle Bin and Home.

use backend_core::{
    actions::{ActionId, Shortcut, Situation},
    items::ItemPath,
    navigation::{Place, is_remote},
    organise::{Listed, LookFor},
};
use backend_engine::{
    archives::{is_archive, stem},
    shell::{App as OtherApp, Verb},
};
use gpui::SharedString;

use super::{
    Shown,
    others::send_to,
    parts::{sort_menu, view_menu},
    paths::{selected_as, these_as},
    rows::{Choice, Menu, Row},
    work::copy_paths,
};
use crate::{
    app::{Command, Organising},
    ui::text::t_with,
};

/// More would only be hard to choose from. Windows' own chooser has the rest.
const MOST_APPS: usize = 6;

/// What Windows says about the one item of a menu.
pub struct Kind {
    pub folder: bool,
    pub verbs: Vec<Verb>,
}

/// The menu for `items`, or for the place itself when there are none.
/// Without a `kind`, one item can be a file or a folder.
pub fn menu(items: &[ItemPath], place: &Place, now: &Situation, shown: &Shown, kind: Option<&Kind>) -> Menu {
    match (place, items) {
        (Place::Folder(folder), []) => empty_space(folder, now, shown),
        (Place::Folder(folder), [first, ..]) => in_folder(Some(folder), first, items, now, kind),
        (Place::List(list), []) => {
            let save = |search: &LookFor| {
                let save = Command::Organise(Organising::SaveSearch(search.clone()));
                vec![Row::ask("pin", "search.save", save)]
            };
            let own = vec![
                Row::action(ActionId::SelectAll, "check", "menus.select_all", now),
                Row::sub("sort", "menus.sort", sort_menu(shown)),
                Row::sub("grid", "menus.view", view_menu(shown)),
                Row::action(ActionId::Refresh, "refresh", "menus.refresh", now),
            ];
            Menu::new(vec![own, if let Listed::Found(search) = list { save(search) } else { Vec::new() }])
        }
        (Place::List(_), [first, ..]) => in_folder(None, first, items, now, kind),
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
        (Place::Settings | Place::Tool(_), _) | (Place::Home, []) => Menu::default(),
        (Place::Home, [first, ..]) => on_home(first, items, kind),
    }
}

fn empty_space(folder: &ItemPath, now: &Situation, shown: &Shown) -> Menu {
    Menu::new(vec![
        vec![
            Row::action(ActionId::NewFolder, "folder-plus", "menus.new_folder", now),
            Row::action(ActionId::NewFile, "file-plus", "menus.new_file", now),
        ],
        vec![
            Row::action(ActionId::Paste, "paste", "menus.paste", now),
            Row::action(ActionId::PasteSpecial, "link", "menus.paste_special", now),
            Row::action(ActionId::Undo, "undo", "menus.undo", now),
        ],
        vec![
            Row::sub("sort", "menus.sort", sort_menu(shown)),
            Row::sub("grid", "menus.view", view_menu(shown)),
            Row::action(ActionId::SelectMatching, "check", "menus.select_matching", now),
            Row::action(ActionId::ShowHidden, "eye", "menus.show_hidden", now).checked(shown.hidden),
            Row::action(ActionId::Refresh, "refresh", "menus.refresh", now),
        ],
        // Other programs cannot look into an archive, and nobody compares what is not on this PC.
        if now.in_archive || now.on_server {
            Vec::new()
        } else {
            let mut both = vec![Row::action(ActionId::FindDuplicates, "copy", "menus.find_duplicates", now)];
            if now.other_in_folder {
                both.push(Row::action(ActionId::Compare, "split", "menus.compare", now));
                both.push(Row::action(ActionId::SyncFolders, "refresh", "menus.sync_folders", now));
            }
            both
        },
        if now.in_archive {
            vec![extract(&[], now), Row::action(ActionId::TestArchive, "check-circle", "menus.test_archive", now)]
        } else {
            terminals(folder, ActionId::OpenTerminal.action().shortcut)
        },
        if now.in_archive || now.on_server {
            vec![copy_folder_path(folder)]
        } else {
            let folder_only = std::slice::from_ref(folder);
            vec![copy_folder_path(folder), these_as(folder_only), show_in_explorer(folder), properties(folder_only)]
        },
    ])
}

/// Extracting `archives`, or the open one when there are none.
fn extract(archives: &[ItemPath], now: &Situation) -> Row {
    let to_folder = Row::action(ActionId::ExtractToFolder, "folder-plus", "menus.extract.to_folder", now);
    let name = match archives {
        [archive] => Some(t_with("menus.extract.to_named", stem(archive)).into()),
        _ => None,
    };
    let rows = vec![
        Row::action(ActionId::ExtractHere, "download", "menus.extract.here", now),
        Row { name, ..to_folder },
        Row::action(ActionId::ExtractSmart, "zip", "menus.extract.smart", now),
        Row::action(ActionId::ExtractTo, "folder-open", "menus.extract.to", now),
    ];
    Row::sub("zip", "menus.extract", Menu::new(vec![rows]))
}

/// What can be done with files of an open archive. Apps and Windows cannot reach them there.
fn in_archive(items: &[ItemPath], now: &Situation, kind: Option<&Kind>) -> Vec<Vec<Row>> {
    let mut open = vec![Row::action(ActionId::Open, open_icon(items, kind), "menus.open", now)];
    if matches!(items, [_]) {
        open.push(Row::action(ActionId::Preview, "eye", "menus.preview", now));
    }
    let out = if now.only_archives {
        vec![extract(items, now)]
    } else {
        vec![
            Row::action(ActionId::ExtractHere, "download", "menus.extract.selected", now),
            Row::action(ActionId::ExtractTo, "folder-open", "menus.extract.to", now),
        ]
    };
    let other_pane =
        now.is_split.then(|| Row::action(ActionId::CopyToOtherPane, "split", "menus.copy_to_other_pane", now));
    let copy_path = Row::action(ActionId::CopyPath, "link", "menus.copy_path", now);
    vec![open, out, other_pane.into_iter().collect(), vec![copy_path]]
}

/// Without a `folder`, the items are of a list and come from many folders.
fn in_folder(
    folder: Option<&ItemPath>,
    first: &ItemPath,
    items: &[ItemPath],
    now: &Situation,
    kind: Option<&Kind>,
) -> Menu {
    let open = Row::action(ActionId::Open, open_icon(items, kind), "menus.open", now);
    let mut open =
        opening(items, kind, open, || Row::action(ActionId::OpenInNewTab, "tab", "menus.open_in_new_tab", now));
    open.push(Row::action(ActionId::Preview, "eye", "menus.preview", now));
    if is_folder(items, kind) {
        open.push(Row::action(ActionId::Pin, "pin", "menus.pin", now));
    }
    if folder.is_none() && items.len() == 1 {
        open.push(Row::ask("up", "menus.show_in_folder", Command::Reveal(first.clone())));
    }
    let mut packing = vec![Row::action(ActionId::MakeArchive, "zip", "menus.make_archive", now)];
    if now.only_archives {
        packing.insert(0, extract(items, now));
        packing.push(Row::action(ActionId::TestArchive, "check-circle", "menus.test_archive", now));
    }
    let mut send = vec![
        Row::action(ActionId::CopyTo, "copy", "menus.copy_to", now),
        Row::action(ActionId::MoveTo, "move", "menus.move_to", now),
    ];
    if now.on_server {
        packing.clear();
    } else if folder.is_some() {
        send.push(Row::action(ActionId::FolderFromSelection, "folder-plus", "menus.folder_from_selection", now));
        send.push(Row::action(ActionId::MakeLink, "link", "menus.make_link", now));
    }
    if now.is_split {
        send.push(Row::action(ActionId::CopyToOtherPane, "split", "menus.copy_to_other_pane", now));
        send.push(Row::action(ActionId::MoveToOtherPane, "move", "menus.move_to_other_pane", now));
    }
    let copy_path = Row::action(ActionId::CopyPath, "link", "menus.copy_path", now);
    let is_shortcut = matches!(items, [item] if item.extension().is_some_and(|it| it.eq_ignore_ascii_case("lnk")));
    let target = is_shortcut.then(|| Row::action(ActionId::GoToTarget, "forward", "menus.go_to_target", now));
    let shelf = Row::action(ActionId::PutOnShelf, "shelf", "menus.put_on_shelf", now);
    let checksums = Row::action(ActionId::Checksums, "shield", "menus.checksums", now);
    let share = Row::action(ActionId::Share, "share", "menus.share", now);
    let more = if now.on_server {
        vec![copy_path]
    } else {
        let compare = (items.len() == 2).then(|| Row::action(ActionId::Compare, "split", "menus.compare", now));
        let sync = now.two_folders.then(|| Row::action(ActionId::SyncFolders, "refresh", "menus.sync_folders", now));
        let ours = [share, send_to(), copy_path, selected_as(now), shelf, checksums];
        let ours = ours.into_iter().chain(compare).chain(sync).collect();
        [verbs(items, kind), target.into_iter().collect(), ours].concat()
    };
    // In a selected folder, otherwise in the open one like the shortcut.
    let terminal = match items {
        [inner] if is_folder(items, kind) => terminals(inner, None),
        _ => folder.map(|folder| terminals(folder, ActionId::OpenTerminal.action().shortcut)).unwrap_or_default(),
    };
    let tiles = vec![
        Row::action(ActionId::Cut, "cut", "menus.cut", now),
        Row::action(ActionId::Copy, "copy", "menus.copy", now),
        Row::action(ActionId::Rename, "edit", "menus.rename", now),
        Row::action(ActionId::Delete, "trash", "menus.delete", now),
    ];
    if now.in_archive {
        return Menu { tiles, ..Menu::new(in_archive(items, now, kind)) };
    }
    Menu { tiles, ..Menu::new(vec![open, packing, send, more, terminal, about_selection(items, now)]) }
}

/// These items are not the selection of a folder, so each command names them.
fn on_home(first: &ItemPath, items: &[ItemPath], kind: Option<&Kind>) -> Menu {
    let open = Row {
        shortcut: ActionId::Open.action().shortcut,
        ..Row::ask(open_icon(items, kind), "menus.open", Command::Open(items.to_vec()))
    };
    let mut open = opening(items, kind, open, || {
        Row::ask("tab", "menus.open_in_new_tab", Command::GoInNewTab(Place::Folder(first.clone())))
    });
    if items.len() == 1 {
        open.push(Row::ask("up", "menus.show_in_folder", Command::Reveal(first.clone())));
    }
    let share = Row::ask("share", "menus.share", Command::Share(items.to_vec()));
    let paths = items.to_vec();
    let copy_path = Row::run("link", "menus.copy_path", move |_, cx| copy_paths(&paths, cx));
    let more = if is_remote(first) {
        vec![copy_path]
    } else {
        [verbs(items, kind), vec![share, send_to(), copy_path, these_as(items)]].concat()
    };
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
    if is_folder(items, kind) || matches!(items, [one] if is_archive(one) && !is_remote(one)) {
        rows.push(new_tab());
    }
    if let [file] = items
        && !is_folder(items, kind)
        && !is_remote(file)
    {
        rows.push(Row::new("grid", "menus.open_with", Choice::ChooseApp(file.clone())));
    }
    rows
}

/// Nothing for a folder on a server, which other programs cannot see.
pub fn terminals(folder: &ItemPath, shortcut: Option<Shortcut<'static>>) -> Vec<Row> {
    if is_remote(folder) {
        return Vec::new();
    }
    let open = |as_admin| Command::OpenTerminal { folder: folder.clone(), as_admin };
    vec![
        Row { shortcut, ..Row::ask("terminal", "menus.open_terminal", open(false)) },
        Row::ask("shield", "menus.open_terminal_as_admin", open(true)),
    ]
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
        Verb::RunAsAdmin => (Some("shield"), "menus.verb.run_as_admin"),
        Verb::RunAsUser => (None, "menus.verb.run_as_user"),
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

/// Works on what is selected, so nothing has to copy a long list of files.
fn about_selection(items: &[ItemPath], now: &Situation) -> Vec<Row> {
    // Nothing of Windows and of other programs reaches a server.
    if now.on_server {
        return Vec::new();
    }
    let mut rows = one_item(items);
    rows.push(Row::action(ActionId::CheckForViruses, "shield", "menus.check_for_viruses", now));
    rows.push(Row::action(ActionId::ShowProperties, "info", "menus.properties", now));
    rows
}

fn about(items: &[ItemPath]) -> Vec<Row> {
    if items.iter().any(|item| is_remote(item)) {
        return Vec::new();
    }
    let mut rows = one_item(items);
    rows.push(Row::ask("shield", "menus.check_for_viruses", Command::CheckForViruses(items.to_vec())));
    rows.push(properties(items));
    rows
}

fn one_item(items: &[ItemPath]) -> Vec<Row> {
    let [item] = items else { return Vec::new() };
    vec![show_in_explorer(item), Row::ask("history", "menus.older_versions", Command::ShowVersions(item.clone()))]
}

fn show_in_explorer(place: &ItemPath) -> Row {
    Row::new("window", "menus.show_in_explorer", Choice::ShowInExplorer(place.clone()))
}

fn copy_folder_path(folder: &ItemPath) -> Row {
    let folder = folder.clone();
    Row::run("link", "menus.copy_path", move |_, cx| copy_paths(std::slice::from_ref(&folder), cx))
}

pub fn properties(items: &[ItemPath]) -> Row {
    Row {
        shortcut: ActionId::ShowProperties.action().shortcut,
        ..Row::ask("info", "menus.properties", Command::ShowProperties(items.to_vec()))
    }
}
