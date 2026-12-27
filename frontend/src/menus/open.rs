//! What is known about the open menu and the one beside it.

use backend_core::settings::MenuEdit;
use gpui::{Bounds, FocusHandle, Pixels, Point, ScrollHandle, Subscription, Task, Window};

use super::{keys, place, rows::Menu};
use crate::app::Run;

pub struct Open {
    pub menu: Menu,
    /// Its corner. It stays there when rows are added.
    pub corner: Point<Pixels>,
    /// The row that is lit.
    pub at: Option<usize>,
    pub scroll: ScrollHandle,
    pub beside: Option<Beside>,
    /// The pointer is on its way to another row.
    pub crossing: Option<Task<()>>,
    pub focus: FocusHandle,
    /// What had the keyboard before. It gets it back.
    pub before: Option<FocusHandle>,
    pub run: Run,
    /// The user's changes, for what comes later. Empty for menus that cannot be changed.
    pub edit: MenuEdit,
    pub _left: Subscription,
}

/// The menu that a row opened.
pub struct Beside {
    /// The row it belongs to.
    pub of: usize,
    /// The row that is lit. `None` while the keyboard is still in the first menu.
    pub at: Option<usize>,
    pub has_keyboard: bool,
    pub scroll: ScrollHandle,
}

impl Open {
    pub fn menu_beside(&self) -> Option<&Menu> {
        self.menu.row(self.beside.as_ref()?.of)?.sub.as_ref()
    }

    /// Where the menus are in the window now.
    pub fn areas(&self, window: &Window) -> (Bounds<Pixels>, Option<Bounds<Pixels>>) {
        let whole = window.viewport_size();
        let main = place::fixed(&self.menu, self.corner, whole);
        let beside = self.beside.as_ref().zip(self.menu_beside()).map(|(beside, menu)| {
            let top = main.top() + place::row_top(&self.menu, beside.of).0 + self.scroll.offset().y;
            place::beside(menu, main, top, whole)
        });
        (main, beside)
    }

    /// Moves the keyboard into the menu beside the lit row. `false` when there is none.
    pub fn go_beside(&mut self) -> bool {
        let Some((at, sub)) = self.at.and_then(|at| Some((at, self.menu.row(at)?.sub.as_ref()?))) else {
            return false;
        };
        self.beside = Some(Beside { at: keys::first(sub), has_keyboard: true, ..Beside::new(at) });
        true
    }
}

impl Beside {
    pub fn new(of: usize) -> Self {
        Self { of, at: None, has_keyboard: false, scroll: ScrollHandle::new() }
    }
}
