//! Puts a folder's items in order: folders first, then by the chosen column.

use super::{Item, ItemKind, names::push_sort_text};
use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
    time::{SystemTime, UNIX_EPOCH},
};

/// The column a folder is sorted by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortBy {
    #[default]
    Name,
    Date,
    Type,
    Size,
}

/// The column and its direction. Folders come first in both directions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SortOrder {
    pub by: SortBy,
    pub descending: bool,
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
    /// The first 16 bytes of the text, which settle most comparisons.
    start: u128,
    text: (usize, usize),
    item: usize,
}

/// The positions of all `items` in the asked order, or `None` when stopped.
///
/// Items that are equal in the column go by name. Equal names keep the order they came in.
pub fn sort_items(items: &[Item], order: SortOrder, stopped: &dyn Fn() -> bool) -> Option<Vec<usize>> {
    let ranks = ranks(items, order.by);
    let mut text = Vec::with_capacity(items.len() * 24);
    let mut keys = Vec::with_capacity(items.len());
    for (item, Item { name, kind, .. }) in items.iter().enumerate() {
        if item % STEP == 0 && stopped() {
            return None;
        }
        let from = text.len();
        push_sort_text(name, &mut text);
        let rank = ranks.get(item).copied().unwrap_or(0);
        keys.push(Key {
            kind: *kind,
            // Flipping the bits turns the order around, and unlike a minus it never overflows.
            rank: if order.descending { !rank } else { rank },
            start: first_bytes(&text[from..]),
            text: (from, text.len()),
            item,
        });
    }

    let names_descend = order.descending && order.by == SortBy::Name;
    let compare = |a: &Key, b: &Key| {
        a.kind.cmp(&b.kind).then(a.rank.cmp(&b.rank)).then_with(|| {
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

fn type_ranks(items: &[Item]) -> Vec<i64> {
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
mod tests {
    use super::super::names::tests::{file, folder};
    use super::*;
    use std::{cell::Cell, time::Duration};

    fn sorted(items: &[Item], by: SortBy, descending: bool) -> Vec<&str> {
        let rows = sort_items(items, SortOrder { by, descending }, &|| false).unwrap();
        rows.into_iter().map(|row| items[row].name.as_str()).collect()
    }

    #[test]
    fn names_are_in_natural_order_with_folders_first() {
        let items = [
            file("file10.txt"),
            file("File2.txt"),
            folder("zoo"),
            file("file 1.txt"),
            file("été"),
            folder("album 12"),
            file("_first"),
            folder("album 3"),
            file("file2b"),
            file("1"),
        ];
        let folders = ["album 3", "album 12", "zoo"];
        let files = ["_first", "1", "file 1.txt", "File2.txt", "file2b", "file10.txt", "été"];
        assert_eq!(sorted(&items, SortBy::Name, false), [&folders[..], &files[..]].concat());
        let backwards = |names: &[&'static str]| names.iter().rev().copied().collect::<Vec<_>>();
        assert_eq!(sorted(&items, SortBy::Name, true), [backwards(&folders), backwards(&files)].concat());
    }

    #[test]
    fn other_columns_fall_back_to_the_name() {
        let day = |days: u64| Some(UNIX_EPOCH + Duration::from_secs(days * 86_400));
        let old = Some(UNIX_EPOCH - Duration::from_secs(86_400));
        let items = [
            Item { size: 5, modified: day(2), ..file("c.txt") },
            Item { size: 5, modified: day(2), ..file("b.JPG") },
            Item { size: 9, modified: old, ..file("a.txt") },
            Item { size: 0, modified: None, ..file("d.jpg") },
            Item { modified: day(9), ..folder("z.a") },
            Item { modified: day(9), ..folder("y.b") },
        ];
        assert_eq!(sorted(&items, SortBy::Date, false), ["y.b", "z.a", "d.jpg", "a.txt", "b.JPG", "c.txt"]);
        assert_eq!(sorted(&items, SortBy::Date, true), ["y.b", "z.a", "b.JPG", "c.txt", "a.txt", "d.jpg"]);
        assert_eq!(sorted(&items, SortBy::Size, false), ["y.b", "z.a", "d.jpg", "b.JPG", "c.txt", "a.txt"]);
        assert_eq!(sorted(&items, SortBy::Size, true), ["y.b", "z.a", "a.txt", "b.JPG", "c.txt", "d.jpg"]);
        assert_eq!(sorted(&items, SortBy::Type, false), ["y.b", "z.a", "b.JPG", "d.jpg", "a.txt", "c.txt"]);
        assert_eq!(sorted(&items, SortBy::Type, true), ["y.b", "z.a", "a.txt", "c.txt", "b.JPG", "d.jpg"]);
    }

    #[test]
    fn equal_items_keep_the_order_they_came_in() {
        // More than one piece, so joining the pieces is tested too.
        let items: Vec<Item> = (0..PIECE * 2 + 10).map(|n| file(if n % 2 == 0 { "b" } else { "a" })).collect();
        for descending in [false, true] {
            let rows = sort_items(&items, SortOrder { by: SortBy::Name, descending }, &|| false).unwrap();
            let (first, second) = rows.split_at(items.len() / 2);
            assert!(first.is_sorted() && second.is_sorted());
            assert_eq!(items[first[0]].name, if descending { "b" } else { "a" });
        }
    }

    #[test]
    fn sorting_can_be_stopped() {
        assert_eq!(sort_items(&[file("a")], SortOrder::default(), &|| true), None);
        assert_eq!(sort_items(&[], SortOrder::default(), &|| false), Some(Vec::new()));
        // Leaving a huge folder must also stop the joining at the end.
        let items = vec![file("a"); PIECE * 4];
        let looks = Cell::new(0);
        let stop_at = |last| {
            looks.set(0);
            sort_items(&items, SortOrder::default(), &|| looks.replace(looks.get() + 1) == last)
        };
        assert!(stop_at(usize::MAX).is_some());
        let joining = looks.get() - 1;
        assert_eq!(joining, items.len().div_ceil(STEP) + 4 + 2);
        assert_eq!(stop_at(joining), None);
    }
}
