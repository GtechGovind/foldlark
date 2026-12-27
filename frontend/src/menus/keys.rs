//! Where the arrow keys lead inside one menu. Greyed-out rows are skipped.

use super::rows::Menu;

/// The next row down, or up. The tiles count as one row. After the last comes the first.
pub fn vertical(menu: &Menu, now: Option<usize>, is_down: bool) -> Option<usize> {
    let tiles = menu.tiles.len();
    let tile = now.filter(|at| *at < tiles).or_else(|| free(menu).next().filter(|at| *at < tiles));
    let rows = free(menu).filter(|at| *at >= tiles);
    let stops: Vec<usize> = tile.into_iter().chain(rows).collect();
    let last = stops.len().checked_sub(1)?;
    let next = match now.and_then(|now| stops.iter().position(|at| *at == now)) {
        // The rows are what the eye is on. The tiles are one step up from there.
        None if is_down => usize::from(tile.is_some()).min(last),
        None => last,
        Some(at) if is_down => (at + 1) % stops.len(),
        Some(at) => at.checked_sub(1).unwrap_or(last),
    };
    stops.get(next).copied()
}

/// The next tile to the side. `None` when `now` is not a tile.
pub fn sideways(menu: &Menu, now: Option<usize>, is_right: bool) -> Option<usize> {
    let tiles: Vec<usize> = free(menu).take_while(|at| *at < menu.tiles.len()).collect();
    let at = tiles.iter().position(|at| Some(*at) == now)?;
    let step = if is_right { 1 } else { tiles.len() - 1 };
    tiles.get((at + step) % tiles.len()).copied()
}

pub fn first(menu: &Menu) -> Option<usize> {
    free(menu).next()
}

pub fn last(menu: &Menu) -> Option<usize> {
    free(menu).last()
}

fn free(menu: &Menu) -> impl Iterator<Item = usize> {
    menu.all().enumerate().filter(|(_, row)| row.blocked.is_none()).map(|(at, _)| at)
}
