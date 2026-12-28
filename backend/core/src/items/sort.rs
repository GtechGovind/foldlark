//! Puts a folder's items in order: folders first if the user likes that, then by the chosen column.

use super::{Item, ItemKind, names::push_sort_text};
use serde::{Deserialize, Serialize};
use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
    time::{SystemTime, UNIX_EPOCH},
};

/// The column a folder is sorted by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortBy {
    #[default]
    Name,
    Date,
    Type,
    Size,
}

/// A column and its direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Column {
    pub by: SortBy,
    pub descending: bool,
}

/// What decides the order of a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SortOrder {
    pub by: SortBy,
    pub descending: bool,
    /// Decides between items that are equal in the first column.
    pub then: Option<Column>,
    /// Folders come before files in both directions. Otherwise they are sorted among them.
    pub folders_first: bool,
}

impl Default for SortOrder {
    fn default() -> Self {
        Self { by: SortBy::default(), descending: false, then: None, folders_first: true }
    }
}

/// Items read between two looks at `stopped`.
const STEP: usize = 4096;
/// Items sorted between two looks at `stopped`.
const PIECE: usize = 50_000;

/// Everything needed to compare two items without reading them again.
struct Key {
    kind: ItemKind,
    /// The date, type or size as a number. Zero when sorting by name.
    rank: i64,
    /// The same for the second column.
    then: i64,
    /// The first 16 bytes of the text, which settle most comparisons.
    start: u128,
    text: (usize, usize),
    item: usize,
}

/// The positions of all `items` in the asked order, or `None` when stopped.
///
/// Items that are equal in every column go by name. Equal names keep the order they came in.
pub fn sort_items(items: &[Item], order: SortOrder, stopped: &dyn Fn() -> bool) -> Option<Vec<usize>> {
    let then = order.then.filter(|then| then.by != order.by);
    let (first, second) = (ranks(items, order.by), then.map_or_else(Vec::new, |then| ranks(items, then.by)));
    // Flipping the bits turns the order around, and unlike a minus it never overflows.
    let turned = |rank: i64, descending: bool| if descending { !rank } else { rank };
    let of = |ranks: &[i64], item: usize| ranks.get(item).copied().unwrap_or(0);
    let mut text = Vec::with_capacity(items.len() * 24);
    let mut keys = Vec::with_capacity(items.len());
    for (item, Item { name, kind, .. }) in items.iter().enumerate() {
        if item % STEP == 0 && stopped() {
            return None;
        }
        let from = text.len();
        push_sort_text(name, &mut text);
        keys.push(Key {
            kind: *kind,
            rank: turned(of(&first, item), order.descending),
            then: turned(of(&second, item), then.is_some_and(|then| then.descending)),
            start: first_bytes(&text[from..]),
            text: (from, text.len()),
            item,
        });
    }

    let by_name = Column { by: SortBy::Name, descending: true };
    let names_descend = then == Some(by_name) || order.descending && order.by == SortBy::Name;
    let compare = |a: &Key, b: &Key| {
        let kinds = if order.folders_first { a.kind.cmp(&b.kind) } else { Ordering::Equal };
        kinds.then(a.rank.cmp(&b.rank)).then(a.then.cmp(&b.then)).then_with(|| {
            let names = compare_names(a, b, &text, items);
            if names_descend { names.reverse() } else { names }
        })
    };
    // Each round after the first only joins pieces that are in order already.
    let mut piece = PIECE;
    loop {
        for piece in keys.chunks_mut(piece) {
            if stopped() {
                return None;
            }
            piece.sort_by(compare);
        }
        if piece >= keys.len() {
            break;
        }
        piece *= 2;
    }
    Some(keys.into_iter().map(|key| key.item).collect())
}

fn compare_names(a: &Key, b: &Key, text: &[u8], items: &[Item]) -> Ordering {
    a.start
        .cmp(&b.start)
        .then_with(|| text[a.text.0..a.text.1].cmp(&text[b.text.0..b.text.1]))
        // "File1" and "file01" read the same. The exact name keeps their order fixed.
        .then_with(|| items[a.item].name.cmp(&items[b.item].name))
}

fn first_bytes(text: &[u8]) -> u128 {
    let mut start = [0; 16];
    let len = text.len().min(16);
    start[..len].copy_from_slice(&text[..len]);
    u128::from_be_bytes(start)
}

/// One number for each item that sorts like its column. Empty when sorting by name.
fn ranks(items: &[Item], by: SortBy) -> Vec<i64> {
    match by {
        SortBy::Name => Vec::new(),
        SortBy::Date => items.iter().map(|item| item.modified.map_or(i64::MIN, date_rank)).collect(),
        // A folder's own size is not shown yet, so folders stay in name order.
        SortBy::Size => items.iter().map(|item| i64::try_from(item.size).unwrap_or(i64::MAX)).collect(),
        SortBy::Type => type_ranks(items),
    }
}

/// Windows counts dates in steps of 100 nanoseconds, so nothing is lost.
fn date_rank(date: SystemTime) -> i64 {
    let steps = |nanoseconds: u128| i64::try_from(nanoseconds / 100).unwrap_or(i64::MAX);
    match date.duration_since(UNIX_EPOCH) {
        Ok(after) => steps(after.as_nanos()),
        Err(before) => -steps(before.duration().as_nanos()),
    }
}

pub(super) fn type_ranks(items: &[Item]) -> Vec<i64> {
    // A folder has few different endings, so only those are put in order.
    let different: HashSet<&str> = items.iter().map(Item::ending).collect();
    let mut types: Vec<(String, &str)> = different.into_iter().map(|ending| (ending.to_lowercase(), ending)).collect();
    types.sort_unstable();
    let mut ranks = HashMap::new();
    let mut rank = 0;
    for (place, (small, ending)) in types.iter().enumerate() {
        // "JPG" and "jpg" are one type.
        if place > 0 && types[place - 1].0 != *small {
            rank += 1;
        }
        ranks.insert(*ending, rank);
    }
    items.iter().map(|item| ranks.get(item.ending()).copied().unwrap_or(0)).collect()
}

#[cfg(test)]
#[path = "../../tests/unit/items/sort.rs"]
mod tests;
