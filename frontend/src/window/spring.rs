//! Files held still over a folder, a tab or a part of the path open it, so they can be dropped deeper inside. When
//! they leave the window without being dropped, everything is again as it was.

use std::time::Duration;

use backend_core::{
    items::ItemPath,
    navigation::{Panes, Place, Side, TabId},
};
use gpui::{
    App, Context, DragMoveEvent, Entity, ExternalPaths, FileDropEvent, InteractiveElement, MouseUpEvent, Pixels, Point,
    StyleRefinement, Styled, Task, Window, px,
};

use super::{MainWindow, going::Step, pane::Pane};
use crate::ui::theme::colors;

/// Long enough to pass over a folder on the way to another one.
const HOLD: Duration = Duration::from_millis(800);
/// After something has opened, the pointer must move this far, or folders below it would open one after the other.
const MOVED: Pixels = px(6.);

/// What opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Spot {
    Folder(Side, ItemPath),
    Tab(TabId),
    Place(Place),
}

#[derive(Default)]
pub(super) struct Spring {
    /// What is below the pointer in the event that is going on.
    seen: Option<Spot>,
    held: Option<(Spot, Task<()>)>,
    opened_at: Option<Point<Pixels>>,
    before: Option<Before>,
    /// Files are held over the window.
    pub(super) has_files: bool,
    /// They are over the shelf in the event that is going on.
    pub(super) is_over_shelf: bool,
}

/// How the window was before the first thing opened.
struct Before {
    tab: TabId,
    changed: Vec<(TabId, Panes)>,
}

/// Opens `spot` when files are held over the element.
pub(super) fn springs<E: InteractiveElement + Styled>(element: E, spot: Spot, cx: &mut Context<MainWindow>) -> E {
    let raised = colors(cx).raised;
    element.drag_over::<ExternalPaths>(move |style: StyleRefinement, _, _, _| style.bg(raised)).on_drag_move(
        cx.listener(move |this, event: &DragMoveEvent<ExternalPaths>, _, _| {
            if event.bounds.contains(&event.event.position) {
                this.spring.seen = Some(spot.clone());
            }
        }),
    )
}

/// The front sheet lies over the ones behind.
pub(super) fn covers<E: InteractiveElement>(element: E, cx: &mut Context<MainWindow>) -> E {
    element.on_drag_move(cx.listener(|this, event: &DragMoveEvent<ExternalPaths>, _, _| {
        if event.bounds.contains(&event.event.position) {
            this.spring.seen = None;
        }
    }))
}

impl MainWindow {
    /// Hears of every move before the elements that [`springs`] made, and looks at the result after them.
    pub(super) fn files_move(
        &mut self,
        event: &DragMoveEvent<ExternalPaths>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.spring.seen = None;
        self.spring.is_over_shelf = false;
        if !self.spring.has_files {
            self.spring.has_files = true;
            cx.notify();
        }
        let at = event.event.position;
        cx.defer_in(window, move |this, window, cx| this.hold(at, window, cx));
    }

    /// Hears when the files are dropped or leave the window.
    pub(super) fn watch_files(this: Entity<Self>, window: &mut Window) {
        let dropped = this.clone();
        window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
            if phase.capture() {
                dropped.update(cx, |this, cx| {
                    if std::mem::take(&mut this.spring).has_files {
                        cx.notify();
                    }
                });
            }
        });
        window.on_mouse_event(move |event: &FileDropEvent, phase, window, cx| {
            if phase.capture() && matches!(event, FileDropEvent::Exited) {
                this.update(cx, |this, cx| {
                    this.spring_back(window, cx);
                    cx.notify();
                });
            }
        });
    }

    fn hold(&mut self, at: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        if self.spring.is_over_shelf {
            self.files_over_shelf(cx);
            self.spring.seen = None;
        }
        let is_still = |opened: Point<Pixels>| (at.x - opened.x).abs() < MOVED && (at.y - opened.y).abs() < MOVED;
        if self.spring.opened_at.is_some_and(is_still) {
            return;
        }
        self.spring.opened_at = None;
        let spot = self.held_folder(cx).or(self.spring.seen.take()).filter(|spot| !self.is_open(spot));
        if self.spring.held.as_ref().map(|(held, _)| held) == spot.as_ref() {
            return;
        }
        self.spring.held = spot.map(|spot| {
            let opens = cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(HOLD).await;
                // The window may be closed by now.
                let _ = this.update_in(cx, |this, window, cx| this.spring_open(at, window, cx));
            });
            (spot, opens)
        });
    }

    /// The folder row below the files, in one of the panes.
    fn held_folder(&self, cx: &App) -> Option<Spot> {
        let id = self.tabs.active()?.id();
        [Side::Left, Side::Right].into_iter().find_map(|side| {
            let folder = self.panes.get(&(id, side)).and_then(Pane::shown_folder)?;
            Some(Spot::Folder(side, folder.read(cx).held_folder()?))
        })
    }

    fn is_open(&self, spot: &Spot) -> bool {
        match spot {
            Spot::Folder(..) => false,
            Spot::Tab(id) => self.tabs.active().is_some_and(|tab| tab.id() == *id),
            Spot::Place(place) => self.current().is_some_and(|(_, current)| current == *place),
        }
    }

    fn spring_open(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        // Its own task is in there, and ends here anyway.
        let Some((spot, _)) = self.spring.held.take() else { return };
        let Some(tab) = self.tabs.active().map(|tab| tab.id()) else { return };
        self.remember_positions(tab, cx);
        let before = self.spring.before.get_or_insert_with(|| Before { tab, changed: Vec::new() });
        if !matches!(spot, Spot::Tab(_))
            && !before.changed.iter().any(|(id, _)| *id == tab)
            && let Some(open) = self.tabs.get(tab)
        {
            before.changed.push((tab, open.panes.clone()));
        }
        self.spring.opened_at = Some(at);
        match spot {
            Spot::Tab(id) => self.choose_tab(id, window, cx),
            Spot::Place(place) => self.go_to(Step::To(place), window, cx),
            Spot::Folder(side, folder) => {
                if let Some(tab) = self.tabs.active_mut() {
                    tab.panes.activate(side);
                }
                self.go_to(Step::To(Place::Folder(folder)), window, cx);
            }
        }
    }

    fn spring_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(before) = std::mem::take(&mut self.spring).before else { return };
        for (id, panes) in before.changed {
            let Some(tab) = self.tabs.get_mut(id) else { continue };
            let is_other = |side| {
                let place = |panes: &Panes| panes.side(side).map(|history| history.current().place.clone());
                place(&tab.panes) != place(&panes)
            };
            let sides: Vec<Side> = [Side::Left, Side::Right].into_iter().filter(|side| is_other(*side)).collect();
            tab.panes = panes;
            for side in sides {
                self.show_place((id, side), window, cx);
            }
        }
        // Closed meanwhile, the tab that is open now stays.
        self.tabs.activate(before.tab);
        self.show_tab(window, cx);
    }
}

#[cfg(test)]
#[path = "../../tests/unit/window/spring.rs"]
mod tests;
