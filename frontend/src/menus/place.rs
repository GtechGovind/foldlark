//! Where a menu goes in the window. Its size is known before it is drawn, so it never jumps.

use gpui::{Bounds, Pixels, Point, Size, point, px, size};

use super::rows::Menu;
use crate::ui::touch;

pub const PADDING: Pixels = px(8.);
/// A line between two groups, with the space around it.
pub const LINE: Pixels = px(13.);
pub const TILE: Pixels = px(58.);
/// Between the tiles and the rows.
pub const TILE_GAP: Pixels = px(8.);
/// The least width. Long words need more.
pub const WIDTH: Pixels = px(300.);
/// Space that stays free between the menu and the edge of the window.
const EDGE: Pixels = px(8.);
/// Between a menu and the one beside it, or the button above it.
pub const BESIDE: Pixels = px(4.);

/// Every row, so that a finger or a shaky hand can hit it.
pub fn row() -> Pixels {
    px(touch::target(36.))
}

pub fn height(menu: &Menu) -> Pixels {
    let tiles = if menu.tiles.is_empty() { px(0.) } else { TILE + TILE_GAP };
    let rows: usize = menu.groups.iter().map(Vec::len).sum();
    PADDING * 2. + tiles + row() * rows + LINE * menu.groups.len().saturating_sub(1)
}

/// The top of a row inside its menu, and its number among everything drawn there, lines included.
pub fn row_top(menu: &Menu, at: usize) -> (Pixels, usize) {
    if at < menu.tiles.len() {
        return (PADDING, 0);
    }
    let mut left = at - menu.tiles.len();
    let is_tiled = !menu.tiles.is_empty();
    let mut top = if is_tiled { PADDING + TILE + TILE_GAP } else { PADDING };
    let mut child = usize::from(is_tiled);
    for group in &menu.groups {
        if left < group.len() {
            return (top + row() * left, child + left);
        }
        left -= group.len();
        top += row() * group.len() + LINE;
        child += group.len() + 1;
    }
    (top, child)
}

/// A menu with its corner at `at`, moved so far that it is inside the window. A low window makes it scroll.
pub fn main(menu: &Menu, at: Point<Pixels>, window: Size<Pixels>) -> Bounds<Pixels> {
    let area = fitted(menu, window);
    let inside = |at: Pixels, length: Pixels, whole: Pixels| at.min(whole - length - EDGE).max(EDGE);
    let corner = point(inside(at.x, area.width, window.width), inside(at.y, area.height, window.height));
    Bounds::new(corner, area)
}

/// The corner of a menu beside the row that starts at `row_top` in the window: right of it, or left when there is more
/// room. It gets `more` rows later.
pub fn beside(
    menu: &Menu,
    more: usize,
    parent: Bounds<Pixels>,
    row_top: Pixels,
    window: Size<Pixels>,
) -> Point<Pixels> {
    let width = fitted(menu, window).width;
    let (right, left) = (parent.right() + BESIDE, parent.left() - BESIDE - width);
    let x = if right + width + EDGE > window.width && left >= EDGE { left } else { right };
    corner(menu, more, point(x, row_top - PADDING), window)
}

/// The corner of a menu that gets `more` rows later. They find room below, and nothing above them moves.
pub fn corner(menu: &Menu, more: usize, at: Point<Pixels>, window: Size<Pixels>) -> Point<Pixels> {
    let extra = if more == 0 { px(0.) } else { LINE + row() * more };
    let highest = (window.height - height(menu) - extra - EDGE).max(EDGE);
    point(main(menu, at, window).left(), at.y.min(highest).max(EDGE))
}

/// A menu that stays at `corner`, however long it gets. What has no room is scrolled to.
pub fn fixed(menu: &Menu, corner: Point<Pixels>, window: Size<Pixels>) -> Bounds<Pixels> {
    let area = fitted(menu, window);
    let room = window.height - corner.y - EDGE;
    if corner.x + area.width + EDGE > window.width || room < row() + PADDING * 2. {
        // The window got smaller.
        return main(menu, corner, window);
    }
    Bounds::new(corner, size(area.width, area.height.min(room)))
}

fn fitted(menu: &Menu, window: Size<Pixels>) -> Size<Pixels> {
    size(menu.width.min(window.width - EDGE * 2.), height(menu).min(window.height - EDGE * 2.))
}

#[cfg(test)]
#[path = "../../tests/unit/menus/place.rs"]
mod tests;
