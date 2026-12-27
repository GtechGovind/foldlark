//! Every menu that opens with the right mouse button or from a button.
//!
//! [`show`] is the big one for files and folders. The small ones come from the functions of `parts`
//! and open with [`open`]. What other programs add comes later, from the engine, and goes
//! below our own rows.

mod draw;
mod edit;
mod editor;
mod items;
mod keys;
mod layer;
mod open;
mod others;
mod parts;
mod place;
mod rows;
#[cfg(test)]
#[path = "../../tests/unit/menus/rows.rs"]
mod rows_tests;
#[cfg(test)]
#[path = "../../tests/unit/menus.rs"]
mod tests;
mod work;

use backend_core::{actions::Situation, items::ItemPath, items::SortOrder, navigation::Place};
use backend_engine::menus::Target;
use gpui::{App, Pixels, Point, Window};

use crate::app::{Backend, Run};

pub use layer::{MenuLayer, layer};
pub use parts::{
    Dropped, Heard, arrange_menu, drive_menu, drop_menu, new_menu, pin_menu, sort_menu, tab_menu, view_menu,
};
pub use rows::{Choice, Menu, Row};
pub use work::{choose_app, copy_paths, give, problem, show_properties};

/// How the folder is shown now, for the check marks.
#[derive(Clone, Copy, Debug, Default)]
pub struct Shown {
    pub icons: bool,
    pub order: SortOrder,
    pub is_grouped: bool,
    /// Hidden files are shown.
    pub hidden: bool,
    /// The details panel is open.
    pub details: bool,
}

/// What a right-click was on.
pub struct Request {
    /// Empty for the folder itself.
    pub items: Vec<ItemPath>,
    pub place: Place,
    pub now: Situation,
    pub shown: Shown,
    pub position: Point<Pixels>,
    pub run: Run,
}

/// Opens the menu for files, folders or an empty place. The window must draw [`layer`], where it appears.
pub fn show(request: Request, window: &mut Window, cx: &mut App) {
    if Backend::engine(cx).menus.are_allowed() {
        layer::with(window, cx, |layer, window, cx| layer.show(request, window, cx));
    }
}

/// Asks what to do with `files` that were dragged to the folder `to` with the right button.
pub fn show_drop(
    files: Vec<ItemPath>,
    to: ItemPath,
    position: Point<Pixels>,
    heard: Heard<Dropped>,
    run: Run,
    window: &mut Window,
    cx: &mut App,
) {
    layer::with(window, cx, |layer, window, cx| {
        layer.open(drop_menu(heard), position, run, window, cx);
        layer.ask_others(Target { folder: to, items: files, is_drop: true }, cx);
    });
}

/// Opens any other menu with its corner at `position`.
pub fn open(menu: Menu, position: Point<Pixels>, run: Run, window: &mut Window, cx: &mut App) {
    layer::with(window, cx, |layer, window, cx| layer.open(menu, position, run, window, cx));
}
