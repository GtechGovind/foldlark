//! Makes a menu the way the user wants it: entries hidden, renamed, pinned to the top or moved.
//!
//! What other programs add comes after the menu has opened. For an entry with a place of its own among the others, a
//! grey row waits there, so that nothing moves when it arrives.

use backend_core::{
    items::ItemPath,
    navigation::Place,
    settings::{MenuEdit, can_shift},
};

use super::{
    items::Kind,
    rows::{Choice, Menu, Row},
};

/// The label of rows of other programs that are not below ours.
const PLACED: &str = "menus.other.placed";
/// Between the program and its entry. Our own labels never have it.
const OF_PROGRAM: char = '/';

/// With more files than this, the menu counts as one for several types.
const MOST_LOOKED_AT: usize = 1000;

/// A menu before the user's changes.
#[derive(Default)]
pub struct Plain {
    /// Changes are kept for each of these, such as ".txt".
    pub kind: String,
    pub menu: Menu,
}

/// What the changes of a menu are remembered by.
pub fn kind_of(items: &[ItemPath], place: &Place, kind: Option<&Kind>) -> String {
    let ending = |item: &ItemPath| {
        let ending = item.extension().map(|ending| ending.to_string_lossy().to_lowercase());
        ending.map_or_else(|| "file".into(), |ending| format!(".{ending}"))
    };
    match (place, items) {
        (Place::RecycleBin, []) => "bin".into(),
        (Place::RecycleBin, _) => "deleted".into(),
        (_, []) => "background".into(),
        (_, [_]) if kind.is_some_and(|kind| kind.folder) => "folder".into(),
        // Looking at each of them would hold up the menu.
        (_, items) if items.len() > MOST_LOOKED_AT => "several".into(),
        (_, [first, more @ ..]) => {
            let first = ending(first);
            if more.iter().all(|item| ending(item) == first) { first } else { "several".into() }
        }
    }
}

/// How the id of an entry of another program is made.
pub fn id_of_other(add_on: &str, label: &str) -> String {
    format!("{add_on}{OF_PROGRAM}{label}")
}

/// The menu with the user's changes. `is_awaited` says whether an entry of another program may still come.
/// For the editor, hidden entries stay in.
pub fn edited(plain: &Menu, edit: &MenuEdit, with_hidden: bool, is_awaited: &dyn Fn(&str) -> bool) -> Menu {
    let is_shown = |id: &str| with_hidden || !edit.is_hidden(id);
    let mut menu = plain.clone();
    for row in menu.all_mut() {
        rename(row, edit);
    }
    menu.tiles.retain(|row| is_shown(row.id()));
    menu.groups.iter_mut().for_each(|group| group.retain(|row| is_shown(row.id())));
    let take = |id: &String, menu: &mut Menu| {
        let row = take(menu, id);
        row.or_else(|| (id.contains(OF_PROGRAM) && is_shown(id) && is_awaited(id)).then(|| awaited(id, edit)))
    };
    let pinned: Vec<Row> = edit.pinned.iter().filter_map(|id| take(id, &mut menu)).collect();
    if let [tiles, parts @ ..] = &edit.parts[..] {
        menu.tiles.sort_by_key(|row| tiles.iter().position(|id| id == row.id()).unwrap_or(usize::MAX));
        let placed = parts.iter().map(|part| part.iter().filter_map(|id| take(id, &mut menu)).collect()).collect();
        let rest = std::mem::replace(&mut menu.groups, placed);
        add_rest(&mut menu.groups, rest, plain);
    }
    menu.groups.insert(0, pinned);
    Menu { tiles: menu.tiles, ..Menu::new(menu.groups) }
}

fn take(menu: &mut Menu, id: &str) -> Option<Row> {
    menu.groups.iter_mut().find_map(|group| Some(group.remove(group.iter().position(|row| row.id() == id)?)))
}

/// Rows that the user's order does not name, such as those of a newer version, go below the one they were below.
fn add_rest(groups: &mut Vec<Vec<Row>>, rest: Vec<Vec<Row>>, plain: &Menu) {
    let mut others = Vec::new();
    for row in rest.into_iter().flatten() {
        if row.id.is_some() {
            others.push(row);
            continue;
        }
        let above: Vec<&str> = plain.groups.iter().flatten().map(Row::id).take_while(|id| *id != row.id()).collect();
        let place = above.iter().rev().find_map(|id| {
            let at = |group: &Vec<Row>| group.iter().position(|row| row.id() == *id);
            groups.iter().enumerate().find_map(|(group, rows)| Some((group, at(rows)?)))
        });
        match (place, groups.first_mut()) {
            (Some((group, at)), _) => groups[group].insert(at + 1, row),
            (None, Some(first)) => first.insert(0, row),
            (None, None) => groups.push(vec![row]),
        }
    }
    groups.push(others);
}

fn rename(row: &mut Row, edit: &MenuEdit) {
    if let Some(name) = edit.names.get(row.id()) {
        row.name = Some(name.clone().into());
    }
}

/// A row for an entry whose program has not answered yet.
fn awaited(id: &str, edit: &MenuEdit) -> Row {
    let own = id.split_once(OF_PROGRAM).map_or(id, |(_, label)| label);
    let name = edit.names.get(id).map_or(own, String::as_str).to_owned();
    Row { id: Some(id.to_owned().into()), name: Some(name.into()), ..Row::note(PLACED) }
}

/// Puts what a program answered where the user wants it. Returns the rows without a place of their own.
pub fn arrive(menu: &mut Menu, rows: Vec<Row>, edit: &MenuEdit) -> Vec<Row> {
    let mut rest = Vec::new();
    for mut row in rows.into_iter().filter(|row| !edit.is_hidden(row.id())) {
        rename(&mut row, edit);
        let waits = |old: &&mut Row| is_waiting(old) && old.id() == row.id();
        match menu.groups.iter_mut().flatten().find(waits) {
            Some(old) => *old = Row { label: PLACED, ..row },
            None => rest.push(row),
        }
    }
    rest
}

/// Whether the program of this row has not answered.
pub fn is_waiting(row: &Row) -> bool {
    row.label == PLACED && matches!(row.choice, Choice::Nothing) && row.sub.is_none()
}

/// The order of the menu as it is kept: the tiles first, and without what is pinned.
pub fn parts(menu: &Menu, edit: &MenuEdit) -> Vec<Vec<String>> {
    let ids = |rows: &Vec<Row>| rows.iter().map(|row| row.id().to_owned()).collect();
    let groups = menu.groups.iter().filter(|group| !group.iter().any(|row| edit.is_pinned(row.id())));
    [ids(&menu.tiles)].into_iter().chain(groups.map(ids)).collect()
}

/// Whether an entry can go up or down from where it is now.
pub fn can_move(menu: &Menu, edit: &MenuEdit, id: &str, is_down: bool) -> bool {
    match edit.pinned.iter().position(|pinned| pinned == id) {
        Some(at) => {
            if is_down {
                at + 1 < edit.pinned.len()
            } else {
                at > 0
            }
        }
        None => can_shift(&parts(menu, edit), id, is_down),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/menus/edit.rs"]
mod tests;
