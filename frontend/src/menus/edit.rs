//! Makes a menu the way the user wants it: entries hidden, renamed, pinned to the top, moved, or put on the other level.
//!
//! What other programs add comes after the menu has opened. For an entry that the user put on the first level, a grey
//! row waits there, so that nothing moves when it arrives.

use backend_core::{
    items::ItemPath,
    navigation::Place,
    settings::{MenuEdit, can_shift},
};

use super::{
    items::Kind,
    levels::Levels,
    others::OTHER,
    rows::{Menu, Row},
    scripts::SCRIPTS,
};
use crate::ui::text::t;

/// Between the program and its entry. Our own labels never have it.
const OF_PROGRAM: char = '/';

/// With more files than this, the menu counts as one for several types.
const MOST_LOOKED_AT: usize = 1000;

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

pub fn is_other(id: &str) -> bool {
    id.contains(OF_PROGRAM)
}

/// Whether an entry comes only after the menu has opened: one of another program, or the scripts.
pub fn comes_later(id: &str) -> bool {
    id == SCRIPTS || is_other(id)
}

/// The menu with the user's changes. `is_awaited` says whether an entry that comes later has a place of its own.
/// The others stay below "More" and "Other apps", so that nothing moves. For the editor, hidden entries stay in.
pub fn edited(plain: &Levels, edit: &MenuEdit, with_hidden: bool, is_awaited: &dyn Fn(&str) -> bool) -> Levels {
    let is_shown = |id: &str| with_hidden || !edit.is_hidden(id);
    let mut now = plain.clone();
    now.all_mut().for_each(|row| rename(row, edit));
    now.first.tiles.retain(|row| is_shown(row.id()));
    let Levels { first, more, others } = &mut now;
    let rows = first.groups.iter_mut().chain(more.iter_mut()).chain(others.iter_mut());
    rows.for_each(|group| group.retain(|row| is_shown(row.id())));

    let lowered = edit.more.iter().filter_map(|id| take(&mut first.groups, id)).collect();
    more.insert(0, lowered);
    let mut raise = |id: &String| {
        if comes_later(id) && !is_awaited(id) {
            return None;
        }
        let row = take(&mut first.groups, id).or_else(|| take(more, id));
        let row = row.or_else(|| take(others.as_mut_slice(), id));
        row.or_else(|| (comes_later(id) && is_shown(id)).then(|| awaited(id, edit)))
    };
    let pinned: Vec<Row> = edit.pinned.iter().filter_map(&mut raise).collect();
    let mut raised: Vec<Row> = edit.first.iter().filter_map(&mut raise).collect();
    if let [tiles, parts @ ..] = &edit.parts[..] {
        first.tiles.sort_by_key(|row| tiles.iter().position(|id| id == row.id()).unwrap_or(usize::MAX));
        let mut rest = std::mem::take(&mut first.groups);
        rest.push(raised);
        first.groups = parts.iter().map(|part| part.iter().filter_map(|id| take(&mut rest, id)).collect()).collect();
        raised = rest.pop().unwrap_or_default();
        add_rest(&mut first.groups, rest, &plain.first);
    }
    // Above the last group, which is the terminal and the properties.
    first.groups.retain(|group| !group.is_empty());
    first.groups.insert(first.groups.len().saturating_sub(1), raised);
    first.groups.insert(0, pinned);
    first.groups.retain(|group| !group.is_empty());
    now
}

fn take(groups: &mut [Vec<Row>], id: &str) -> Option<Row> {
    groups.iter_mut().find_map(|group| Some(group.remove(group.iter().position(|row| row.id() == id)?)))
}

/// Rows that the user's order does not name, such as those of a newer version, go below the one they were below.
fn add_rest(groups: &mut Vec<Vec<Row>>, rest: Vec<Vec<Row>>, plain: &Menu) {
    for row in rest.into_iter().flatten() {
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
}

fn rename(row: &mut Row, edit: &MenuEdit) {
    if let Some(name) = edit.names.get(row.id()) {
        row.name = Some(name.clone().into());
    }
}

/// A row for an entry that has not come yet.
fn awaited(id: &str, edit: &MenuEdit) -> Row {
    let own = id.split_once(OF_PROGRAM).map_or_else(|| t(SCRIPTS), |(_, label)| label);
    let name = edit.names.get(id).map_or(own, String::as_str).to_owned();
    Row { id: Some(id.to_owned().into()), name: Some(name.into()), ..Row::note(OTHER) }
}

/// The order of the first level as it is kept: the tiles first, and without what is pinned.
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
