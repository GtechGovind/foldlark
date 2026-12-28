//! What is known about the open menu and the one beside it.

use gpui::{Bounds, FocusHandle, Pixels, Point, ScrollHandle, SharedString, Size, Subscription, Task, Window};

use super::{
    draw::name,
    keys,
    levels::{Live, WAITING},
    place,
    rows::Menu,
};
use crate::app::Run;

/// Rows that a list may get, as long as nobody knows better.
pub const USUAL: usize = 8;

pub struct Open {
    pub menu: Menu,
    /// Its corner. It stays there when rows are added.
    pub corner: Point<Pixels>,
    /// The row that is lit.
    pub at: Option<usize>,
    pub scroll: ScrollHandle,
    pub beside: Option<Beside>,
    /// The names of the lists that are open inside the menus beside.
    pub unfolded: Vec<SharedString>,
    /// The pointer is on its way to another row.
    pub crossing: Option<Task<()>>,
    pub focus: FocusHandle,
    /// What had the keyboard before. It gets it back.
    pub before: Option<FocusHandle>,
    pub run: Run,
    /// Makes the menu again when more is known. `None` for small menus and the editor.
    pub live: Option<Live>,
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
    /// Its corner, and what the first menu was scrolled by and how large the window was then.
    pub corner: Option<(Point<Pixels>, Pixels, Size<Pixels>)>,
}

impl Open {
    pub fn menu_beside(&self) -> Option<&Menu> {
        self.menu.row(self.beside.as_ref()?.of)?.sub.as_ref()
    }

    /// Whether the menu beside the row with this label is open.
    pub fn shows_beside(&self, label: &str) -> bool {
        self.beside.as_ref().and_then(|beside| self.menu.row(beside.of)).is_some_and(|row| row.label == label)
    }

    /// Where the menus are in the window now. "Other apps" gets as many rows as `usual`, as far as we know.
    pub fn areas(&mut self, usual: usize, window: &Window) -> (Bounds<Pixels>, Option<Bounds<Pixels>>) {
        let whole = window.viewport_size();
        let main = place::fixed(&self.menu, self.corner, whole);
        let scrolled = self.scroll.offset().y;
        let beside = self.beside.as_mut().and_then(|beside| {
            let row = self.menu.row(beside.of)?;
            let menu = row.sub.as_ref()?;
            let corner = match beside.corner {
                Some((corner, by, size)) if (by, size) == (scrolled, whole) => corner,
                _ => {
                    let more = match menu.all().last()?.label {
                        WAITING => usual.saturating_sub(menu.all().count()),
                        "menus.looking_for_apps" | "menus.send_to.looking" => USUAL,
                        _ => 0,
                    };
                    let top = main.top() + place::row_top(&self.menu, beside.of).0 + scrolled;
                    place::beside(menu, more, main, top, whole)
                }
            };
            beside.corner = Some((corner, scrolled, whole));
            Some(place::fixed(menu, corner, whole))
        });
        (main, beside)
    }

    /// Opens the list of a row of the menu beside below that row, or closes it.
    pub fn toggle(&mut self, at: usize) {
        let Some(name) = self.menu_beside().and_then(|menu| menu.row(at)).map(name) else { return };
        match self.unfolded.iter().position(|open| *open == name) {
            Some(open) => drop(self.unfolded.remove(open)),
            None => self.unfolded.push(name),
        }
        self.menu.unfold(&self.unfolded);
        let Some((menu, beside)) = self.menu_beside().zip(self.beside.as_ref()) else { return };
        // As much of the list as there is room for.
        let depth = menu.row(at).map_or(0, |row| row.inside);
        let list = menu.all().skip(at + 1).take_while(|row| row.inside > depth).count();
        beside.scroll.scroll_to_item(place::row_top(menu, at + list).1);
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
        Self { of, at: None, has_keyboard: false, scroll: ScrollHandle::new(), corner: None }
    }
}
