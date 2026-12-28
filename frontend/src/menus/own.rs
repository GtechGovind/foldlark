//! Rows for many files at once: changing pictures, the user's own commands, and lists of files.

use backend_core::{
    actions::{ActionId, Needs, Situation, own::OwnCommand},
    items::ItemPath,
    navigation::Place,
    operations::split::whole_name,
};
use backend_engine::media::is_picture;
use gpui::{App, SharedString};

use super::{
    Request,
    items::{Kind, levels},
    levels::Levels,
    rows::{Menu, Row, reason},
};
use crate::app::{Backend, Command};

/// The menu with what the settings add to it.
pub fn whole(request: &Request, kind: Option<&Kind>, cx: &App) -> Levels {
    let mut levels = levels(&request.items, &request.place, &request.now, &request.shown, kind);
    if matches!(request.place, Place::Folder(_) | Place::List(_)) {
        let own = Backend::engine(cx).settings.read(|settings| settings.own_commands.clone());
        add_rows(&mut levels, &request.items, &request.now, &own, kind.is_some_and(|kind| !kind.folder));
    }
    levels
}

/// Adds the rows to "More" of a folder or of items in it. Where no terminal can work, they cannot either.
fn add_rows(levels: &mut Levels, items: &[ItemPath], now: &Situation, own: &[OwnCommand], is_file: bool) {
    let has_terminal = levels.first.all().any(|row| row.label == "menus.open_terminal");
    let checks = levels.more.iter_mut().find(|group| group.iter().any(|row| row.label == "menus.checksums"));
    let mut lists = Vec::new();
    if let Some(checks) = checks {
        if items.iter().any(|item| is_picture(item)) {
            checks.push(Row::action(ActionId::ChangePictures, "image", "menus.change_pictures", now));
        }
        if let ([file], true) = (items, is_file) {
            match file.file_name().and_then(|name| whole_name(name.to_str()?)) {
                Some(_) => checks.push(Row::action(ActionId::JoinParts, "file", "menus.join", now)),
                None => lists.push(Row::sub("split", "menus.split", split_menu(now))),
            }
        }
    }
    if has_terminal {
        lists.push(Row::sub("code", "menus.own", own_menu(now, own)));
    }
    // The list of a single file is of no use.
    if has_terminal && items.len() != 1 {
        lists.push(Row::sub("list", "menus.list", list_menu(now)));
    }
    if !lists.is_empty() {
        levels.more.push(lists);
    }
}

fn own_menu(now: &Situation, own: &[OwnCommand]) -> Menu {
    let row = |command: &OwnCommand| Row {
        name: Some(SharedString::from(command.name.clone())),
        blocked: (command.needs_items() && now.selected == 0).then(|| reason(Needs::Selection)),
        ..Row::ask("code", "menus.own", Command::RunOwn(command.clone()))
    };
    let edit = Row::action(ActionId::EditCommands, "edit", "menus.own.edit", now);
    Menu::new(vec![own.iter().map(row).collect(), vec![edit]])
}

fn split_menu(now: &Situation) -> Menu {
    Menu::new(vec![vec![
        Row::action(ActionId::SplitInto10Mb, "split", "menus.split.10_mb", now),
        Row::action(ActionId::SplitInto100Mb, "split", "menus.split.100_mb", now),
        Row::action(ActionId::SplitInto1Gb, "split", "menus.split.1_gb", now),
        Row::action(ActionId::SplitInto4Gb, "split", "menus.split.4_gb", now),
    ]])
}

fn list_menu(now: &Situation) -> Menu {
    Menu::new(vec![
        vec![
            Row::action(ActionId::SaveListAsText, "file", "menus.list.text", now),
            Row::action(ActionId::SaveListAsCsv, "grid", "menus.list.csv", now),
            Row::action(ActionId::SaveListAsJson, "code", "menus.list.json", now),
        ],
        vec![Row::action(ActionId::PrintList, "list", "menus.list.print", now)],
    ])
}

#[cfg(test)]
#[path = "../../tests/unit/menus/own.rs"]
mod tests;
