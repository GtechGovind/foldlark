//! Which rows a menu has, and which of them are greyed out. Nothing is drawn here.

use backend_core::{
    actions::{ActionId, Needs, Shortcut, Situation},
    items::ItemPath,
    navigation::Place,
};
use backend_engine::shell::Verb;

use crate::app::Command;

/// One row. Texts are keys from the language file.
#[derive(Clone)]
pub struct Row {
    pub icon: Option<&'static str>,
    pub label: &'static str,
    pub shortcut: Option<Shortcut<'static>>,
    /// Why it cannot be chosen now.
    pub blocked: Option<&'static str>,
    pub danger: bool,
    pub choice: Choice,
}

/// What choosing a row does.
#[derive(Clone)]
pub enum Choice {
    Ask(Command),
    Verb(ItemPath, Verb),
    ShowInExplorer(ItemPath),
    /// Opens the list of apps beside the row, or Windows' chooser when there is no list.
    OpenWith(ItemPath),
}

/// What Windows says about the one item of a menu.
pub struct Kind {
    pub folder: bool,
    pub verbs: Vec<Verb>,
}

/// The rows, in groups with a line between them. Without a `kind`, one item can be a file or a folder.
pub fn rows(items: &[ItemPath], place: &Place, now: &Situation, kind: Option<&Kind>) -> Vec<Vec<Row>> {
    let action = |id, icon, label| action(id, icon, label, now);
    let groups = match (place, items) {
        (Place::Folder(folder), []) => vec![
            vec![
                action(ActionId::NewFolder, "folder", "menus.new_folder"),
                action(ActionId::NewFile, "plus", "menus.new_file"),
            ],
            vec![action(ActionId::Paste, "paste", "menus.paste"), action(ActionId::Undo, "undo", "menus.undo")],
            vec![
                action(ActionId::SelectAll, "check", "menus.select_all"),
                action(ActionId::GroupByDate, "clock", "menus.group_by_date"),
                action(ActionId::Refresh, "refresh", "menus.refresh"),
            ],
            terminal_rows(folder),
            vec![show_in_explorer(folder)],
        ],
        (Place::Folder(_), _) => {
            let mut open = opening(items, kind, action(ActionId::Open, "folder", "menus.open"), || {
                action(ActionId::OpenInNewTab, "plus", "menus.open_in_new_tab")
            });
            open.push(action(ActionId::Preview, "eye", "menus.preview"));
            let mut change = vec![
                action(ActionId::Cut, "cut", "menus.cut"),
                action(ActionId::Copy, "copy", "menus.copy"),
                action(ActionId::Rename, "edit", "menus.rename"),
            ];
            if is_folder(items, kind) {
                change.push(action(ActionId::Pin, "pin", "menus.pin"));
            }
            let other_pane = if now.is_split {
                vec![
                    action(ActionId::CopyToOtherPane, "split", "menus.copy_to_other_pane"),
                    action(ActionId::MoveToOtherPane, "move", "menus.move_to_other_pane"),
                ]
            } else {
                Vec::new()
            };
            let delete = Row { danger: true, ..action(ActionId::Delete, "trash", "menus.delete") };
            vec![open, change, other_pane, terminals(items, kind), windows(items, kind), vec![delete]]
        }
        (Place::RecycleBin, []) => vec![
            vec![
                action(ActionId::SelectAll, "check", "menus.select_all"),
                action(ActionId::Refresh, "clock", "menus.refresh"),
            ],
            vec![Row { danger: true, ..action(ActionId::EmptyRecycleBin, "trash", "menus.empty_recycle_bin") }],
        ],
        (Place::RecycleBin, _) => vec![
            vec![action(ActionId::RestoreFromBin, "undo", "menus.restore")],
            vec![Row { danger: true, ..action(ActionId::DeleteForever, "trash", "menus.delete_forever") }],
        ],
        (Place::Home, []) => Vec::new(),
        (Place::Home, [first, ..]) => {
            // These items are not the selection of a folder, so each command names them.
            let open = Row {
                shortcut: ActionId::Open.action().shortcut,
                ..ask("folder", "menus.open", Command::Open(items.to_vec()))
            };
            let mut open = opening(items, kind, open, || {
                ask("plus", "menus.open_in_new_tab", Command::GoInNewTab(Place::Folder(first.clone())))
            });
            if items.len() == 1 {
                open.push(ask("up", "menus.show_in_folder", Command::Reveal(first.clone())));
            }
            vec![open, terminals(items, kind), windows(items, kind)]
        }
    };
    groups.into_iter().filter(|group| !group.is_empty()).collect()
}

/// The rows for a pinned folder in the sidebar.
pub fn pinned_rows(folder: &ItemPath) -> Vec<Vec<Row>> {
    let place = Place::Folder(folder.clone());
    vec![
        vec![
            ask("folder", "menus.open", Command::Go(place.clone())),
            ask("plus", "menus.open_in_new_tab", Command::GoInNewTab(place)),
        ],
        terminal_rows(folder),
        vec![show_in_explorer(folder)],
        vec![ask("pin", "menus.unpin", Command::Unpin(folder.clone()))],
    ]
}

/// Open, and what else opens one item: a tab for a folder, another app for a file.
fn opening(items: &[ItemPath], kind: Option<&Kind>, open: Row, new_tab: impl Fn() -> Row) -> Vec<Row> {
    let mut rows = vec![open];
    if is_folder(items, kind) {
        rows.push(new_tab());
    } else if let [file] = items {
        rows.push(row("move", "menus.open_with", Choice::OpenWith(file.clone())));
    }
    rows
}

/// A terminal in the one folder of a menu.
fn terminals(items: &[ItemPath], kind: Option<&Kind>) -> Vec<Row> {
    match items {
        [folder] if is_folder(items, kind) => terminal_rows(folder),
        _ => Vec::new(),
    }
}

fn terminal_rows(folder: &ItemPath) -> Vec<Row> {
    let open = |as_admin| Command::OpenTerminal { folder: folder.clone(), as_admin };
    vec![ask("terminal", "menus.open_terminal", open(false)), ask("shield", "menus.open_terminal_as_admin", open(true))]
}

/// What Windows itself offers for one item.
fn windows(items: &[ItemPath], kind: Option<&Kind>) -> Vec<Row> {
    let [item] = items else { return Vec::new() };
    let verbs = kind.map_or(&[][..], |kind| &kind.verbs);
    verbs.iter().map(|verb| verb_row(item, *verb)).chain([show_in_explorer(item)]).collect()
}

pub fn verb_row(item: &ItemPath, verb: Verb) -> Row {
    let (icon, label) = match verb {
        Verb::Edit => (Some("edit"), "menus.verb.edit"),
        Verb::Print => (None, "menus.verb.print"),
        Verb::Play => (Some("play"), "menus.verb.play"),
        Verb::SetAsWallpaper => (Some("image"), "menus.verb.wallpaper"),
        Verb::PinToHome => (Some("pin"), "menus.verb.pin_to_home"),
    };
    Row { icon, ..row("", label, Choice::Verb(item.clone(), verb)) }
}

fn is_folder(items: &[ItemPath], kind: Option<&Kind>) -> bool {
    items.len() == 1 && kind.is_some_and(|kind| kind.folder)
}

fn show_in_explorer(place: &ItemPath) -> Row {
    row("share", "menus.show_in_explorer", Choice::ShowInExplorer(place.clone()))
}

fn ask(icon: &'static str, label: &'static str, command: Command) -> Row {
    row(icon, label, Choice::Ask(command))
}

fn action(id: ActionId, icon: &'static str, label: &'static str, now: &Situation) -> Row {
    let action = id.action();
    Row {
        shortcut: action.shortcut,
        blocked: action.blocked_by(now).map(reason),
        ..ask(icon, label, Command::Action(id))
    }
}

fn row(icon: &'static str, label: &'static str, choice: Choice) -> Row {
    Row { icon: Some(icon), label, shortcut: None, blocked: None, danger: false, choice }
}

fn reason(need: Needs) -> &'static str {
    match need {
        Needs::Selection => "menus.why.nothing_selected",
        Needs::OneItem => "menus.why.not_one_selected",
        Needs::Folder => "menus.why.not_in_folder",
        Needs::Clipboard => "menus.why.nothing_to_paste",
        Needs::OtherPane | Needs::OtherFolder => "menus.why.other_pane",
        Needs::Undo => "menus.why.nothing_to_undo",
        _ => "menus.why.not_here",
    }
}
