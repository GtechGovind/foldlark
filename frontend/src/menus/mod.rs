//! Every menu that opens with the right mouse button or from a button.
//!
//! [`show`] is the big one for files and folders. The small ones come from the functions of `parts`
//! and open with [`open`]. Only our own rows and what Windows offers by itself. Rows of other
//! programs come from `plugins/shell-host` later.

mod draw;
mod items;
mod keys;
mod layer;
mod open;
mod parts;
mod place;
mod rows;
#[cfg(test)]
#[path = "../../tests/unit/menus/rows.rs"]
mod rows_tests;
#[cfg(test)]
#[path = "../../tests/unit/menus.rs"]
mod tests;
mod views;
mod work;

use backend_core::{
    actions::Situation,
    items::{ItemPath, Kind, SortBy, SortOrder},
    navigation::Place,
    settings::{ViewAs, ViewSource},
};
use gpui::{App, Pixels, Point, Window};

use crate::app::Run;

pub use layer::{MenuLayer, layer};
pub use parts::{Dropped, arrange_menu, drive_menu, drop_menu, new_menu, pin_menu, sort_menu, tab_menu, view_menu};
pub use rows::{Choice, Menu, Row};
pub use work::{choose_app, copy_paths, problem, show_properties};

/// How the folder is shown now, for the check marks.
#[derive(Clone, Debug, Default)]
pub struct Shown {
    pub view_as: ViewAs,
    /// Everything below the folder is shown too.
    pub is_flat: bool,
    pub order: SortOrder,
    /// Divided by this column.
    pub group: Option<SortBy>,
    /// Where the view of this folder comes from.
    pub source: ViewSource,
    /// What most files in it are.
    pub content: Option<Kind>,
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
    layer::with(window, cx, |layer, window, cx| layer.show(request, window, cx));
}

/// Opens any other menu with its corner at `position`.
pub fn open(menu: Menu, position: Point<Pixels>, run: Run, window: &mut Window, cx: &mut App) {
    layer::with(window, cx, |layer, window, cx| layer.open(menu, position, run, window, cx));
}
