//! The rows for tags, collections and notes in the right-click menus.

use std::sync::Arc;

use backend_core::{
    actions::Situation,
    items::ItemPath,
    navigation::{Place, is_remote},
    organise::{List, ListKind},
};
use backend_engine::organise::all_have;
use gpui::App;

use super::{
    now as tags_now,
    tags::{color_of, icon_of},
};
use crate::{
    app::{Command, Organising},
    menus::{Choice, Menu, Row},
};

/// Adds the rows to the menu for `items`, before the last group, which is about the item itself.
pub fn add_to_menu(menu: &mut Menu, items: &[ItemPath], place: &Place, now: &Situation, cx: &App) {
    if items.is_empty() || !matches!(place, Place::Folder(_) | Place::List(_) | Place::Home) {
        return;
    }
    // Nobody finds an item of a server or an archive again after a change.
    let blocked = match () {
        () if now.in_archive => Some("menus.why.in_archive"),
        // All of one folder are at the same place.
        () if items.first().is_some_and(|item| is_remote(item)) => Some("menus.why.on_a_server"),
        () => None,
    };
    if blocked.is_some() {
        let row = |icon, label| Row { blocked, ..Row::new(icon, label, Choice::Nothing) };
        let rows = vec![row("tag", "tools.menu.tags"), row("shelf", "tools.menu.collections")];
        return menu.groups.insert(menu.groups.len().saturating_sub(1), rows);
    }
    // Copied once, because there may be very many.
    let shared: Arc<[ItemPath]> = items.into();
    let mut rows = vec![
        Row::sub("tag", "tools.menu.tags", lists_menu(ListKind::Tag, &shared, cx)),
        Row::sub("shelf", "tools.menu.collections", lists_menu(ListKind::Collection, &shared, cx)),
    ];
    if let [item] = items {
        rows.push(ask("note", "tools.menu.note", Organising::Note(item.clone())));
    }
    if let Place::List(id) = place
        && tags_now(cx).list(*id).is_some_and(|list| list.kind != ListKind::Search)
    {
        let out = Organising::Mark { items: shared, list: *id, on: false };
        rows.push(ask("close", "tools.menu.take_out", out));
    }
    menu.groups.insert(menu.groups.len().saturating_sub(1), rows);
}

/// Every tag or collection with a check mark, and one more to make.
fn lists_menu(kind: ListKind, items: &Arc<[ItemPath]>, cx: &App) -> Menu {
    let now = tags_now(cx);
    let row = |list: &List| {
        let on = all_have(&now, items, list.id);
        let change = Organising::Mark { items: items.clone(), list: list.id, on: !on };
        Row {
            name: Some(list.name.clone().into()),
            color: (kind == ListKind::Tag).then(|| color_of(list.look, cx)),
            ..ask(icon_of(list), "tools.list", change).checked(on)
        }
    };
    let new = if kind == ListKind::Tag { "tools.menu.new_tag" } else { "tools.menu.new_collection" };
    Menu::new(vec![
        now.lists.iter().filter(|list| list.kind == kind).map(row).collect(),
        vec![ask("plus", new, Organising::New { kind, items: items.clone() })],
    ])
}

/// The menu of a tag or a collection in the sidebar.
pub fn list_menu(list: &List) -> Menu {
    let place = Place::List(list.id);
    Menu::new(vec![
        vec![
            Row::ask("folder-open", "menus.open", Command::Go(place.clone())),
            Row::ask("tab", "menus.open_in_new_tab", Command::GoInNewTab(place)),
        ],
        vec![
            ask("edit", "tools.menu.change", Organising::Change(list.id)),
            ask("trash", "tools.menu.remove", Organising::Remove(list.id)),
        ],
    ])
}

fn ask(icon: &'static str, label: &'static str, what: Organising) -> Row {
    Row::ask(icon, label, Command::Organise(what))
}
