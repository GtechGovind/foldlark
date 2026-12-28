//! What is needed less often: the rows of "More".

use backend_core::{
    actions::{ActionId, Needs, Situation},
    items::ItemPath,
    navigation::is_remote,
};

use backend_engine::drive_tools::is_image;

use super::{
    others::cloud_service,
    paths::{selected_as, these_as},
    rows::{Choice, Row, reason},
    work::copy_paths,
};
use crate::{app::Command, files::words::Kind};

/// Nobody reads more files at once in an editor, and to look at the names of very many would hold up the menu.
const MOST_IN_EDITOR: usize = 100;

/// For what is selected in a folder, or for the folder itself. Without a `folder`, the items are of a list.
pub fn in_folder(folder: Option<&ItemPath>, items: &[ItemPath], now: &Situation, is_folder: bool) -> Vec<Vec<Row>> {
    let mut groups = match folder {
        Some(folder) if items.is_empty() => empty_space(folder, now),
        _ => selected(folder, items, now, is_folder),
    };
    // What never works in this place is left out. Greyed out are only rows that the user can do something about.
    let never = [Needs::OnDisk, Needs::OnThisPc, Needs::Folder].map(|need| Some(reason(need)));
    groups.iter_mut().for_each(|group| group.retain(|row| !never.contains(&row.blocked)));
    groups
}

fn empty_space(folder: &ItemPath, now: &Situation) -> Vec<Vec<Row>> {
    let rows = vec![
        Row::action(ActionId::PasteSpecial, "link", "menus.paste_special", now),
        Row::action(ActionId::SelectMatching, "check", "menus.select_matching", now),
    ];
    let this = folder.clone();
    let copy_path = Row::run("link", "menus.copy_path", move |_, cx| copy_paths(std::slice::from_ref(&this), cx));
    if now.in_archive {
        let test = Row::action(ActionId::TestArchive, "check-circle", "menus.test_archive", now);
        return vec![rows, vec![test, copy_path]];
    }
    if now.on_server {
        return vec![rows, vec![copy_path]];
    }
    let rules = Row::action(ActionId::FolderRules, "filter", "menus.folder_rules", now);
    let mut looks = vec![Row::action(ActionId::FindDuplicates, "copy", "menus.find_duplicates", now)];
    if now.other_in_folder {
        looks.push(Row::action(ActionId::Compare, "split", "menus.compare", now));
        looks.push(Row::action(ActionId::SyncFolders, "refresh", "menus.sync_folders", now));
    }
    let as_admin = terminal_as_admin(folder);
    let copy_as = these_as(std::slice::from_ref(folder));
    vec![rows, looks, vec![editor(now), rules], vec![copy_path, as_admin, show_in_explorer(folder)], vec![copy_as]]
}

fn selected(folder: Option<&ItemPath>, items: &[ItemPath], now: &Situation, is_folder: bool) -> Vec<Vec<Row>> {
    let mut send = vec![
        Row::action(ActionId::CopyTo, "copy", "menus.copy_to", now),
        Row::action(ActionId::MoveTo, "move", "menus.move_to", now),
    ];
    if now.is_split {
        send.push(Row::action(ActionId::CopyToOtherPane, "split", "menus.copy_to_other_pane", now));
        if !now.in_archive {
            send.push(Row::action(ActionId::MoveToOtherPane, "move", "menus.move_to_other_pane", now));
        }
    }
    send.extend([
        Row::action(ActionId::FolderFromSelection, "folder-plus", "menus.folder_from_selection", now),
        Row::action(ActionId::MakeLink, "link", "menus.make_link", now),
        Row::action(ActionId::PutOnShelf, "shelf", "menus.put_on_shelf", now),
    ]);
    if now.in_archive || now.on_server {
        return vec![send];
    }
    let mut checks = vec![Row::action(ActionId::Checksums, "binary", "menus.checksums", now)];
    if now.only_archives {
        checks.push(Row::action(ActionId::TestArchive, "check-circle", "menus.test_archive", now));
    }
    if items.len() == 2 {
        checks.push(Row::action(ActionId::Compare, "split", "menus.compare", now));
    }
    if now.two_folders {
        checks.push(Row::action(ActionId::SyncFolders, "refresh", "menus.sync_folders", now));
    }
    if let [item] = items {
        checks.push(older_versions(item));
    }
    checks.push(Row::action(ActionId::CheckForViruses, "shield", "menus.check_for_viruses", now));
    let mut places = drive_rows(items, is_folder);
    if is_folder || (items.len() <= MOST_IN_EDITOR && items.iter().all(is_text)) {
        places.push(editor(now));
    }
    if now.in_cloud {
        places.push(Row::action(ActionId::FreeUpSpace, "cloud", "menus.free_space", now));
    }
    if matches!(items, [item] if item.extension().is_some_and(|it| it.eq_ignore_ascii_case("lnk"))) {
        places.push(Row::action(ActionId::GoToTarget, "forward", "menus.go_to_target", now));
    }
    // In a selected folder, otherwise in the open one.
    let terminal = items.first().filter(|_| is_folder).or(folder);
    places.extend(terminal.map(terminal_as_admin));
    if let [item] = items {
        places.push(show_in_explorer(item));
    }
    let cloud = if now.in_cloud { vec![cloud_service()] } else { Vec::new() };
    vec![send, checks, places, vec![selected_as(now)], cloud]
}

/// These items are not the selection of a folder, so each command names them.
pub fn on_home(items: &[ItemPath], is_folder: bool) -> Vec<Vec<Row>> {
    if items.iter().any(|item| is_remote(item)) {
        return Vec::new();
    }
    let (mut checks, mut places) = (Vec::new(), drive_rows(items, is_folder));
    if let [item] = items {
        checks.push(older_versions(item));
        if is_folder {
            places.push(terminal_as_admin(item));
        }
        places.push(show_in_explorer(item));
    }
    checks.push(Row::ask("shield", "menus.check_for_viruses", Command::CheckForViruses(items.to_vec())));
    vec![checks, places, vec![these_as(items)]]
}

fn editor(now: &Situation) -> Row {
    Row::action(ActionId::OpenInEditor, "code", "menus.open_in_editor", now)
}

/// An editor shows only signs for a picture or a program.
fn is_text(item: &ItemPath) -> bool {
    let ending = item.extension().unwrap_or_default().to_string_lossy();
    matches!(Kind::of_ending(&ending), Kind::Text | Kind::Code | Kind::Other)
}

/// An image can be shown as a drive, a folder on another PC can get a letter, and one on this PC can be shared.
fn drive_rows(items: &[ItemPath], is_folder: bool) -> Vec<Row> {
    let [item] = items else { return Vec::new() };
    if is_folder && item.to_string_lossy().starts_with(r"\\") {
        vec![Row::ask("network", "menus.connect_drive", Command::MapDrive(Some(item.clone())))]
    } else if is_folder {
        vec![Row::ask("network", "menus.share_folder", Command::ShareFolder(item.clone()))]
    } else if is_image(item) {
        vec![Row::ask("drive", "menus.mount", Command::Mount(item.clone()))]
    } else {
        Vec::new()
    }
}

fn older_versions(item: &ItemPath) -> Row {
    Row::ask("history", "menus.older_versions", Command::ShowVersions(item.clone()))
}

fn show_in_explorer(place: &ItemPath) -> Row {
    Row::new("window", "menus.show_in_explorer", Choice::ShowInExplorer(place.clone()))
}

pub fn terminal_as_admin(folder: &ItemPath) -> Row {
    let open = Command::OpenTerminal { folder: folder.clone(), as_admin: true };
    Row::ask("shield-user", "menus.open_terminal_as_admin", open)
}
