//! Taking items out of a folder without mixing up which file is which.

use super::Item;

/// Removes the items at the positions in `gone`.
///
/// Returns the new position of every old item, `None` for the removed ones. Give it to
/// [`move_rows`] for each row list and to [`super::Selection::items_moved`].
pub fn remove_items(items: &mut Vec<Item>, gone: &[usize]) -> Vec<Option<usize>> {
    let mut places = vec![Some(0); items.len()];
    for &position in gone {
        if let Some(place) = places.get_mut(position) {
            *place = None;
        }
    }
    for (new, place) in places.iter_mut().flatten().enumerate() {
        *place = new;
    }
    let mut kept = places.iter().map(Option::is_some);
    items.retain(|_| kept.next().unwrap_or(true));
    places
}

/// Points the rows at the new positions and drops the rows of removed items.
pub fn move_rows(rows: &mut Vec<usize>, places: &[Option<usize>]) {
    rows.retain_mut(|row| match places.get(*row).copied().flatten() {
        Some(new) => {
            *row = new;
            true
        }
        None => false,
    });
}

#[cfg(test)]
#[path = "../../tests/unit/items/removal.rs"]
mod tests;
