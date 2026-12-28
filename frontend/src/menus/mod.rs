//! Every menu that opens with the right mouse button or from a button.
//!
//! [`show`] is the big one for files and folders. The small ones come from the functions of `parts` and `drive`,
//! and open with [`open`]. What other programs add comes later, from the engine, and goes
//! into "Other apps".

mod add_ons;
mod draw;
mod drive;
mod edit;
mod editor;
mod items;
mod keys;
mod layer;
mod levels;
mod more;
mod naming;
mod open;
mod others;
mod own;
mod parts;
mod paths;
mod picture;
mod place;
mod rows;
#[cfg(test)]
#[path = "../../tests/unit/menus/rows.rs"]
mod rows_tests;
mod scripts;
#[cfg(test)]
#[path = "../../tests/unit/menus.rs"]
mod tests;
mod views;
mod width;
mod work;

use std::sync::Arc;

use backend_core::{
    actions::Situation,
    items::{ItemPath, Kind, SortBy, SortOrder},
    navigation::Place,
    settings::{ViewAs, ViewSource},
};
use backend_engine::{archives::may_be_inside, menus::Target};
use gpui::{App, Bounds, Pixels, Point, SharedString, Window, point};

use crate::{
    app::{Backend, Run},
    files::ShownColumn,
};
pub(crate) use levels::Levels;

pub use drive::{Leaves, Tools, drive_menu};
pub use layer::{MenuLayer, is_open, layer};
pub use parts::{
    Dropped, Grouping, Heard, arrange_menu, column_menu, drop_menu, groups, new_menu, pin_group_menu, pin_menu,
    server_menu, sort_menu, tab_menu, view_menu, workspace_menu,
};
pub use paths::{copy_paths_as, path_style};
pub use place::WIDTH;
pub use rows::{Choice, Menu, Row};
pub use scripts::open_folder as open_scripts_folder;
pub use work::{choose_app, copy_paths, give, problem, show_windows_properties};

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
    /// The columns beside the names, also the hidden ones.
    pub columns: Vec<ShownColumn>,
    /// The names and roots of the drives that have something in the open Recycle Bin.
    pub bin_drives: Vec<(SharedString, ItemPath)>,
    /// The details panel is open.
    pub details: bool,
    /// These are the photos, which come from many folders.
    pub in_photos: bool,
}

/// What a right-click was on.
pub struct Request {
    /// Empty for the folder itself. Shared, because there may be very many.
    pub items: Arc<[ItemPath]>,
    /// Whether the only item is a folder, as the list shows it.
    pub is_folder: bool,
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

/// Files that were dragged with the right button.
pub struct DropRequest {
    pub files: Vec<ItemPath>,
    /// They are still in an archive, so they can only be copied out of it.
    pub is_packed: bool,
    pub to: ItemPath,
    pub position: Point<Pixels>,
    pub run: Run,
}

/// Asks what to do with files that were dragged with the right button.
pub fn show_drop(request: DropRequest, heard: Heard<Dropped>, window: &mut Window, cx: &mut App) {
    let DropRequest { files, is_packed, to, position, run } = request;
    layer::with(window, cx, |layer, window, cx| {
        let into_archive = may_be_inside(&to);
        let menu = drop_menu(heard, !is_packed, !is_packed && !into_archive);
        // Other programs cannot look into an archive.
        let target = (!is_packed && !into_archive).then_some(Target { folder: to, items: files, is_drop: true });
        layer.close(window, cx);
        layer.start(String::new(), Levels { first: menu, ..Levels::default() }, target, position, run, window, cx);
    });
}

/// Opens the menu of a button below it, with their right edges in line.
pub fn open_below(mut menu: Menu, button: Bounds<Pixels>, run: Run, window: &mut Window, cx: &mut App) {
    width::fit(&mut menu, window, cx);
    let position = button.bottom_right() + point(-menu.width, place::BESIDE);
    open(menu, position, run, window, cx);
}

/// Opens the menu with its corner here, below what opened it. What has no room below is scrolled to.
pub fn open_under(menu: Menu, position: Point<Pixels>, run: Run, window: &mut Window, cx: &mut App) {
    layer::with(window, cx, |layer, window, cx| {
        layer.open(menu, position, run, window, cx);
        if let Some(open) = &mut layer.open {
            open.corner.y = position.y;
        }
    });
}

/// Opens any other menu with its corner at `position`.
pub fn open(menu: Menu, position: Point<Pixels>, run: Run, window: &mut Window, cx: &mut App) {
    layer::with(window, cx, |layer, window, cx| layer.open(menu, position, run, window, cx));
}
