//! The menus for files, folders, the empty part of a folder, the Recycle Bin and Home.

use backend_core::{
    actions::{ActionId, Situation},
    items::ItemPath,
    navigation::{Place, is_remote},
    organise::{Listed, LookFor},
};
use backend_engine::{
    archives::{is_archive, stem},
    shell::{App as OtherApp, Verb},
};
use gpui::{Rgba, SharedString};

use super::{
    Shown,
    levels::Levels,
    more,
    others::send_to,
    parts::{sort_menu, view_menu},
    picture::picture,
    rows::{Choice, Menu, Row},
    work::copy_paths,
};
use crate::{
    app::{Command, FileWork, Organising},
    ui::text::t_with,
};

/// More would only be hard to choose from. Windows' own chooser has the rest.
const MOST_APPS: usize = 6;

/// Verbs of Windows that are in "Other apps".
pub const WITH_OTHERS: [&str; 4] =
    ["menus.verb.edit", "menus.verb.print", "menus.verb.wallpaper", "menus.verb.pin_to_home"];

/// What Windows says about the one item of a menu.
pub struct Kind {
    pub folder: bool,
    pub verbs: Vec<Verb>,
}

/// The menu for `items`, or for the place itself when there are none.
/// Without a `kind`, one item can be a file or a folder.
pub fn levels(items: &[ItemPath], place: &Place, now: &Situation, shown: &Shown, kind: Option<&Kind>) -> Levels {
    let first = match (place, items) {
        (Place::Folder(folder), []) => empty_space(folder, now, shown),
        (Place::Folder(folder), [first, ..]) => in_folder(Some(folder), first, items, now, kind),
        (Place::Photos, []) => Menu::new(vec![
            vec![Row::action(ActionId::ImportPhotos, "download", "action.import_photos", now)],
            vec![
                Row::sub("sort", "menus.sort", sort_menu(shown)),
                Row::sub("grid", "menus.view", view_menu(shown)),
                Row::action(ActionId::SelectAll, "check", "menus.select_all", now),
                Row::action(ActionId::Refresh, "refresh", "menus.refresh", now),
            ],
        ]),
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
        (Place::Photos | Place::List(_), [first, ..]) => in_folder(None, first, items, now, kind),
        (Place::RecycleBin, []) => Menu::new(vec![
            vec![
                Row::action(ActionId::SelectAll, "check", "menus.select_all", now),
                Row::action(ActionId::Refresh, "refresh", "menus.refresh", now),
            ],
            empty_bin(now, shown),
        ]),
        (Place::RecycleBin, _) => Menu::new(vec![
            vec![Row::action(ActionId::RestoreFromBin, "undo", "menus.restore", now)],
            vec![Row::action(ActionId::DeleteForever, "trash", "menus.delete_forever", now).danger()],
        ]),
        (Place::Settings | Place::Tool(_), _) | (Place::Home, []) => Menu::default(),
        (Place::Home, [first, ..]) => on_home(first, items, kind),
    };
    let more = match place {
        Place::Folder(folder) => more::in_folder(Some(folder), items, now, is_folder(items, kind)),
        Place::Photos | Place::List(_) if !items.is_empty() => {
            more::in_folder(None, items, now, is_folder(items, kind))
        }
        Place::Home if !items.is_empty() => more::on_home(items, is_folder(items, kind)),
        _ => Vec::new(),
    };
    // Windows does these with a program of its own, or with that of the file.
    let mut others = if now.in_archive || now.on_server { Vec::new() } else { verbs(items, kind) };
    others.retain(|row| WITH_OTHERS.contains(&row.label));
    Levels { first, more, others: Some(others) }
}

/// For all drives, and for each one when there are several.
fn empty_bin(now: &Situation, shown: &Shown) -> Vec<Row> {
    let one = |(name, root): &(SharedString, ItemPath)| Row {
        id: Some(format!("menus.empty_drive {}", root.display()).into()),
        name: Some(t_with("menus.empty_drive", name).into()),
        ..Row::ask("trash", "menus.empty_drive", Command::Work(FileWork::EmptyRecycleBin(Some(root.clone())))).danger()
    };
    let drives = Some(&shown.bin_drives).filter(|drives| drives.len() > 1);
    let all = Row::action(ActionId::EmptyRecycleBin, "trash", "menus.empty_recycle_bin", now).danger();
    drives.into_iter().flatten().map(one).chain([all]).collect()
}

fn empty_space(folder: &ItemPath, now: &Situation, shown: &Shown) -> Menu {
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
        // Other programs cannot look into an archive.
        if now.in_archive {
            vec![extract(&[], now)]
        } else if now.on_server {
            Vec::new()
        } else {
            let shortcut = Some(ActionId::OpenTerminal);
            vec![terminal(folder, shortcut), properties(std::slice::from_ref(folder))]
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
    vec![open, out, vec![Row::action(ActionId::CopyPath, "link", "menus.copy_path", now)]]
}

/// Without a `folder`, the items are of a list and come from many folders.
fn in_folder(
    folder: Option<&ItemPath>,
    first: &ItemPath,
    items: &[ItemPath],
    now: &Situation,
    kind: Option<&Kind>,
) -> Menu {
    let tiles = vec![
        Row::action(ActionId::Cut, "cut", "menus.cut", now),
        Row::action(ActionId::Copy, "copy", "menus.copy", now),
        Row::action(ActionId::Rename, "edit", "menus.rename", now),
        Row::action(ActionId::Delete, "trash", "menus.delete", now),
    ];
    if now.in_archive {
        return Menu { tiles, ..Menu::new(in_archive(items, now, kind)) };
    }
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
    if folder.is_none() && items.len() == 1 {
        open.push(Row::ask("up", "menus.show_in_folder", Command::Reveal(first.clone())));
    }
    let copy_path = Row::action(ActionId::CopyPath, "link", "menus.copy_path", now);
    // Nothing of Windows and of other programs reaches a server.
    if now.on_server {
        return Menu { tiles, ..Menu::new(vec![open, vec![copy_path]]) };
    }
    let mut give = Vec::new();
    if now.only_archives {
        give.push(extract(items, now));
    }
    give.extend([
        Row::action(ActionId::MakeArchive, "zip", "menus.make_archive", now),
        Row::action(ActionId::Share, "share", "menus.share", now),
        send_to(),
        copy_path,
    ]);
    if now.in_cloud {
        // The other way around is in "More", or the longest menu would not fit into a small window.
        give.push(Row::action(ActionId::KeepOnThisPc, "pin", "menus.keep_here", now));
    }
    // In a selected folder, otherwise in the open one like the shortcut.
    let terminal = match items {
        [inner] if is_folder(items, kind) => Some(terminal(inner, None)),
        _ => folder.map(|folder| terminal(folder, Some(ActionId::OpenTerminal))),
    };
    // It works on what is selected, so nothing has to copy a long list of files.
    let properties = Row::action(ActionId::ShowProperties, "info", "menus.properties", now);
    let about = terminal.into_iter().chain([properties]).collect();
    Menu { tiles, ..Menu::new(vec![open, ways(items, kind), give, about]) }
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
    if items.iter().any(|item| is_remote(item)) {
        return Menu::new(vec![open, vec![copy_path]]);
    }
    let share = Row::ask("share", "menus.share", Command::Share(items.to_vec()));
    let mut about = vec![properties(items)];
    if is_folder(items, kind) {
        about.insert(0, terminal(first, None));
    }
    Menu::new(vec![open, ways(items, kind), vec![share, send_to(), copy_path], about])
}

/// What "Open with" shows.
pub enum Apps {
    Looking,
    /// The apps for a file, and verbs that came too late for the main menu.
    Found(Vec<OtherApp>, Vec<Verb>),
    /// The item turned out to be a folder.
    NotForFolders,
}

/// `text` is the colour of the text beside the icons.
pub fn apps_menu(apps: Apps, file: &ItemPath, text: Rgba) -> Menu {
    let (apps, late) = match apps {
        Apps::Looking => return Menu::new(vec![vec![Row::note("menus.looking_for_apps")]]),
        Apps::NotForFolders => return Menu::new(vec![vec![Row::note("menus.folder_opens_here")]]),
        Apps::Found(apps, late) => (apps, late),
    };
    let app = |mut app: OtherApp| Row {
        picture: app.icon.take().and_then(|icon| picture(icon, text)),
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

pub fn terminal(folder: &ItemPath, shortcut: Option<ActionId>) -> Row {
    let open = Command::OpenTerminal { folder: folder.clone(), as_admin: false };
    Row { shortcut, ..Row::ask("terminal", "menus.open_terminal", open) }
}

/// What Windows itself offers for one item.
fn verbs(items: &[ItemPath], kind: Option<&Kind>) -> Vec<Row> {
    match (items, kind) {
        ([item], Some(kind)) => kind.verbs.iter().map(|verb| verb_row(item, *verb)).collect(),
        _ => Vec::new(),
    }
}

/// The verbs that open the item in another way. They are on the first level.
fn ways(items: &[ItemPath], kind: Option<&Kind>) -> Vec<Row> {
    let mut rows = verbs(items, kind);
    rows.retain(|row| !WITH_OTHERS.contains(&row.label));
    rows
}

fn verb_row(item: &ItemPath, verb: Verb) -> Row {
    let (icon, label) = match verb {
        Verb::Edit => (Some("edit"), "menus.verb.edit"),
        Verb::Print => (None, "menus.verb.print"),
        Verb::Play => (Some("play"), "menus.verb.play"),
        Verb::SetAsWallpaper => (Some("image"), "menus.verb.wallpaper"),
        Verb::PinToHome => (Some("pin"), "menus.verb.pin_to_home"),
        Verb::Mount => (Some("drive"), "menus.mount"),
        Verb::RunAsAdmin => (Some("shield-user"), "menus.verb.run_as_admin"),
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

pub fn properties(items: &[ItemPath]) -> Row {
    Row {
        shortcut: Some(ActionId::ShowProperties),
        ..Row::ask("info", "menus.properties", Command::ShowProperties(items.to_vec()))
    }
}
