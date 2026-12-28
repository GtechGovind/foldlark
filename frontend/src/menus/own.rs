//! Rows for many files at once: changing pictures, the user's own commands, and lists of files.

use backend_core::{
    actions::{ActionId, Needs, Situation, own::OwnCommand},
    items::ItemPath,
    operations::split::whole_name,
};
use backend_engine::media::is_picture;
use gpui::SharedString;

use super::rows::{Menu, Row, reason};
use crate::app::Command;

/// Adds the rows to the menu of a folder or of items in it.
pub fn add_rows(menu: &mut Menu, items: &[ItemPath], now: &Situation, own: &[OwnCommand], is_file: bool) {
    let group_with =
        |menu: &Menu, label| menu.groups.iter().position(|group| group.iter().any(|row| row.label == label));
    if items.iter().any(|item| is_picture(item))
        && let Some(group) = group_with(menu, "menus.checksums")
    {
        menu.groups[group].push(Row::action(ActionId::ChangePictures, "image", "menus.change_pictures", now));
    }
    if let ([file], true, Some(group)) = (items, is_file, group_with(menu, "menus.checksums")) {
        let is_part = file.file_name().and_then(|name| whole_name(name.to_str()?)).is_some();
        menu.groups[group].push(match is_part {
            true => Row::action(ActionId::JoinParts, "file", "menus.join", now),
            false => Row::sub("split", "menus.split", split_menu(now)),
        });
    }
    if let Some(group) = group_with(menu, "menus.open_terminal") {
        menu.groups[group].push(Row::sub("code", "menus.own", own_menu(now, own)));
        if items.is_empty() {
            menu.groups[group].push(Row::action(ActionId::FolderRules, "filter", "menus.folder_rules", now));
        }
        // The list of a single file is of no use.
        if items.len() != 1 {
            menu.groups[group].push(Row::sub("list", "menus.list", list_menu(now)));
        }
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
