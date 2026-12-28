//! How wide a menu has to be, so that long words of any language fit. Known before it is drawn, so it never jumps.

use gpui::{App, FontWeight, Pixels, TextRun, Window, px};

use super::{
    draw::{hint, name},
    place::{PADDING, WIDTH},
    rows::{Menu, Row},
};
use crate::ui::theme::{letters, sizes};

/// Names of apps can have any length. What is longer is cut short.
const MOST: Pixels = px(460.);
/// Beside the texts of a row: its edges, the icon and the space behind that.
const BESIDE_TEXT: Pixels = px(24. + 19. + 13.);
/// The check or the arrow at the end, or the space before the keys.
const END: Pixels = px(30.);
const KEYS: Pixels = px(13.);
/// Around the word of a tile.
const TILE_EDGE: Pixels = px(6.);
const TILE_GAP: Pixels = px(6.);

/// How far the rows of an open list are moved to the right.
pub const INSIDE: Pixels = px(20.);

/// Makes the menu, and those beside its rows, as wide as their longest row.
pub fn fit(menu: &mut Menu, window: &Window, cx: &App) {
    fit_one(menu, false, window, cx);
    for sub in menu.groups.iter_mut().flatten().filter_map(|row| row.sub.as_mut()) {
        fit_one(sub, true, window, cx);
    }
}

/// Keeps the widths of the menu before, so that nothing jumps.
pub fn keep(menu: &mut Menu, before: &Menu) {
    menu.width = before.width;
    for row in menu.groups.iter_mut().flatten() {
        let old = before.all().find(|old| old.id() == row.id()).and_then(|old| old.sub.as_ref());
        if let Some((sub, old)) = row.sub.as_mut().zip(old) {
            sub.width = old.width;
        }
    }
}

fn fit_one(menu: &mut Menu, is_beside: bool, window: &Window, cx: &App) {
    let widest = widest(menu, is_beside, window, cx);
    let tiles = menu.tiles.iter().map(|tile| of_text(&name(tile), letters(12., cx), window) + TILE_EDGE * 2.);
    let tile = tiles.fold(px(0.), Pixels::max);
    let tiles = tile * menu.tiles.len() + TILE_GAP * menu.tiles.len().saturating_sub(1);
    menu.width = (widest.max(tiles) + PADDING * 2.).ceil().clamp(WIDTH, MOST);
}

/// In a menu beside, the lists of its rows open inside it.
fn widest(menu: &Menu, with_lists: bool, window: &Window, cx: &App) -> Pixels {
    let of = |row: &Row| {
        let list = row.sub.as_ref().filter(|_| with_lists).map(|menu| widest(menu, true, window, cx) + INSIDE);
        of_row(row, window, cx).max(list.unwrap_or_default())
    };
    menu.groups.iter().flatten().map(of).fold(px(0.), Pixels::max)
}

fn of_row(row: &Row, window: &Window, cx: &App) -> Pixels {
    let keys = hint(row, cx).filter(|_| row.name.is_none());
    let keys = keys.map_or(px(0.), |keys| of_text(&keys, letters(12.5, cx), window) + KEYS);
    let end = if row.sub.is_some() || row.checked == Some(true) { END } else { px(0.) };
    of_text(&name(row), px(sizes(cx).text), window) + BESIDE_TEXT + keys + end
}

fn of_text(text: &gpui::SharedString, size: Pixels, window: &Window) -> Pixels {
    let mut font = window.text_style().font();
    font.family = crate::ui::theme::FONT.into();
    font.weight = FontWeight(500.);
    let run = TextRun { len: text.len(), font, ..TextRun::default() };
    window.text_system().shape_line(text.clone(), size, &[run], None).width
}

#[cfg(test)]
#[path = "../../tests/unit/menus/width.rs"]
mod tests;
