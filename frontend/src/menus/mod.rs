//! The right-click menu for files, folders, pinned folders, the empty part of a folder and the
//! Recycle Bin.
//!
//! Only our own rows and what Windows offers by itself. Rows of other programs come from
//! `plugins/shell-host` later.

mod draw;
mod layer;
mod rows;
#[cfg(test)]
#[path = "../../tests/unit/menus/rows.rs"]
mod rows_tests;
#[cfg(test)]
#[path = "../../tests/unit/menus.rs"]
mod tests;

use backend_core::{actions::Situation, items::ItemPath, navigation::Place};
use gpui::{App, Pixels, Point, Window};

use crate::app::Run;

pub use layer::{MenuLayer, choose_app, layer};

/// Opens the menu at `position` for `items`, or for the folder itself when there are none.
///
/// The window must draw [`layer`], where the menu appears.
pub fn show(
    items: Vec<ItemPath>,
    place: &Place,
    now: Situation,
    position: Point<Pixels>,
    run: Run,
    window: &mut Window,
    cx: &mut App,
) {
    let request = layer::Request { items, place: place.clone(), now, position, run };
    layer::with(window, cx, |layer, window, cx| layer.show(request, window, cx));
}

/// Opens the menu of a pinned folder in the sidebar.
pub fn show_pinned(folder: &ItemPath, position: Point<Pixels>, run: Run, window: &mut Window, cx: &mut App) {
    let rows = rows::pinned_rows(folder);
    layer::with(window, cx, |layer, window, cx| layer.open(rows, position, None, &run, window, cx));
}

/// What to tell the user, as a key of the language file, for an error code of `Engine::shell`.
pub fn problem(code: &str) -> &'static str {
    match code {
        "not_found" => "menus.problem.not_found",
        "access_denied" => "menus.problem.access_denied",
        "no_app" => "menus.problem.no_app",
        "clipboard_busy" => "menus.problem.clipboard_busy",
        "nothing_selected" => "menus.problem.nothing_selected",
        _ => "menus.problem.failed",
    }
}
