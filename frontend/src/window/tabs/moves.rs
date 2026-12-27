//! Opens, closes and moves tabs, also between windows.

use backend_core::navigation::{Place, Side, Tab, TabId, Tabs};
use gpui::{Context, Pixels, Point, Window};

use crate::app::Backend;
use crate::window::{MainWindow, opening, stack::TOP};

impl MainWindow {
    pub(in crate::window) fn open_tab(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        self.tabs.open(place, true);
        self.show_tab(window, cx);
    }

    /// Opens a tab without showing it. It loads when it is first shown.
    pub(in crate::window) fn open_behind(&mut self, place: Place, cx: &mut Context<Self>) {
        if let Place::Folder(folder) = &place {
            Backend::engine(cx).home.opened(folder, true);
        }
        self.tabs.open(place, false);
        cx.notify();
    }

    pub(in crate::window) fn choose_tab(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        self.tabs.activate(id);
        self.show_tab(window, cx);
    }

    pub(in crate::window) fn change_tab(&mut self, change: fn(&mut Tabs), window: &mut Window, cx: &mut Context<Self>) {
        change(&mut self.tabs);
        self.show_tab(window, cx);
    }

    /// Moves the active tab one position. It stops at the ends.
    pub(in crate::window) fn shift_tab(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some(id) = self.tabs.active().map(Tab::id) else { return };
        if let Some(at) = self.tabs.all().iter().position(|tab| tab.id() == id) {
            let last = self.tabs.all().len() - 1;
            self.tabs.move_to(id, at.saturating_add_signed(by).min(last));
            cx.notify();
        }
    }

    pub(in crate::window) fn with_active_tab(
        &mut self,
        work: fn(&mut Self, TabId, &mut Window, &mut Context<Self>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = self.tabs.active().map(Tab::id) {
            work(self, id, window, cx);
        }
    }

    pub(in crate::window) fn duplicate_tab(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        self.remember_positions(id, cx);
        self.tabs.duplicate(id);
        self.show_tab(window, cx);
    }

    pub(in crate::window) fn toggle_pin(&mut self, id: TabId, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(pinned) = self.tabs.get(id).map(Tab::is_pinned) {
            self.tabs.set_pinned(id, !pinned);
            cx.notify();
        }
    }

    /// Dropping the views cancels what they still load. After the last tab the window closes.
    pub(in crate::window) fn close_tab(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.get(id) {
            self.keep_closed(tab, cx);
        }
        self.take_tab(id, window, cx);
    }

    pub(in crate::window) fn take_tab(
        &mut self,
        id: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Tab> {
        let tab = self.tabs.take(id)?;
        for side in [Side::Left, Side::Right] {
            self.panes.remove(&(id, side));
        }
        self.end_going(cx);
        if self.tabs.is_empty() {
            window.remove_window();
        } else {
            self.show_tab(window, cx);
        }
        Some(tab)
    }

    /// Gives a tab its own window, with its corner at `at` on the screen. The only tab of a window has one already.
    pub(in crate::window) fn pull_out(
        &mut self,
        id: TabId,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.tabs.all().len() < 2 {
            return;
        }
        self.remember_positions(id, cx);
        if let Some(tab) = self.take_tab(id, window, cx) {
            opening::open_tabs(Tabs::from_tab(tab), at, cx);
        }
    }

    /// A dragged tab was let go anywhere but on a tab. Windows tells only the window where the drag began.
    pub(in crate::window) fn tab_dropped_outside(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.dragged.take().filter(|_| cx.has_active_drag()) else { return };
        let bounds = window.bounds();
        let on_screen = bounds.origin + position;
        if bounds.contains(&on_screen) {
            // The empty part of the title bar means the last position.
            if position.y < gpui::px(TOP) {
                self.tabs.move_to(id, self.tabs.all().len());
                cx.notify();
            } else {
                self.pull_out(id, Some(on_screen), window, cx);
            }
            return;
        }
        let own = window.window_handle();
        // Later, because looking at the other windows is not possible while this one is updated.
        let this = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            let target = opening::windows(cx).into_iter().find(|(other, _)| {
                *other != own && other.update(cx, |_, window, _| window.bounds().contains(&on_screen)).unwrap_or(false)
            });
            let _ = this.update(cx, |this, cx| match target {
                Some((other, view)) => {
                    this.remember_positions(id, cx);
                    let Some(tab) = this.take_tab(id, window, cx) else { return };
                    cx.defer(move |cx| {
                        // It was open a moment ago, so this only fails when the app closes.
                        let _ = other.update(cx, |_, window, cx| {
                            let _ = view.update(cx, |view, cx| view.adopt(tab, window, cx));
                        });
                    });
                }
                None => this.pull_out(id, Some(on_screen), window, cx),
            });
        });
    }

    /// Takes in a tab from another window, as the last one.
    pub(in crate::window) fn adopt(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.tabs.insert(tab, self.tabs.all().len());
        self.show_tab(window, cx);
        window.activate_window();
    }
}
