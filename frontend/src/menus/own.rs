//! Rows for many files at once: changing pictures, the user's own commands, and lists of files.

use backend_core::{
    actions::{ActionId, Needs, Situation, own::OwnCommand},
    items::ItemPath,
};
use backend_engine::media::is_picture;
use gpui::SharedString;

use super::rows::{Menu, Row, reason};
use crate::app::Command;

/// Adds the rows to the menu of a folder or of items in it.
pub fn add_rows(menu: &mut Menu, items: &[ItemPath], now: &Situation, own: &[OwnCommand]) {
    let group_with =
        |menu: &Menu, label| menu.groups.iter().position(|group| group.iter().any(|row| row.label == label));
    if items.iter().any(|item| is_picture(item))
        && let Some(group) = group_with(menu, "menus.checksums")
    {
        menu.groups[group].push(Row::action(ActionId::ChangePictures, "image", "menus.change_pictures", now));
    }
    if let Some(group) = group_with(menu, "menus.open_terminal") {
        menu.groups[group].push(Row::sub("code", "menus.own", own_menu(now, own)));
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
