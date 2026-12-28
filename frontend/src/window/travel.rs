//! The buttons Back and Forward with their list of places, and the icon of the open folder, which can be dragged.

use backend_core::{actions::ActionId, items::ItemPath, navigation::Place};
use gpui::{
    AppContext, Context, Div, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    ParentElement, Pixels, Point, Role, Stateful, StatefulInteractiveElement, Styled, Window, div, point, px,
};
use gpui_component::Disableable;

use super::{MainWindow, going::Step, stack::TOP, tabs::bar::DragLabel, words::place_name};
use crate::{
    files,
    menus::{self, Menu, Row},
    ui::{
        controls::{icon_button, with_shortcut},
        icons::folder,
        text::t,
    },
};

/// So many places fit in a menu.
const MOST: usize = 15;

/// The icon of the folder while Windows has not taken over the drag yet.
struct DraggedFolder;

impl MainWindow {
    /// Back or Forward. The right button lists the places it leads to.
    pub(super) fn step_button(&self, forward: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (name, label, action) = match forward {
            false => ("back", "window.back", ActionId::GoBack),
            true => ("forward", "window.forward", ActionId::GoForward),
        };
        let is_off = action.action().blocked_by(&self.situation(false, cx)).is_some();
        div()
            .debug_selector(move || name.into())
            .child(
                icon_button(name, name, with_shortcut(t(label), action, cx))
                    .disabled(is_off)
                    .on_click(cx.listener(move |this, _, window, cx| this.run_action(action, window, cx))),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.show_steps(forward, event.position, window, cx);
                }),
            )
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                if key.key == "menu" || key.key == "f10" && key.modifiers.shift {
                    cx.stop_propagation();
                    this.show_steps(forward, point(px(12.), px(TOP)), window, cx);
                }
            }))
    }

    fn show_steps(&mut self, forward: bool, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let menu = self.steps(forward, cx);
        if !menu.is_empty() {
            menus::open(menu, at, self.run.clone(), window, cx);
        }
    }

    /// The places behind or ahead, the nearest first.
    fn steps(&self, forward: bool, cx: &Context<Self>) -> Menu {
        let Some(panes) = self.active_panes() else { return Menu::default() };
        let row = |(at, place): (usize, &Place)| {
            let view = cx.weak_entity();
            let icon = super::words::place_icon(place).unwrap_or("folder");
            let row = Row::run(icon, "window.folder", move |window, cx| {
                // The window may be closing.
                let _ = view.update(cx, |this, cx| this.go_to(Step::Jump { forward, steps: at + 1 }, window, cx));
            });
            Row { name: Some(place_name(place, &self.sidebar.drives).into()), ..row }
        };
        Menu::new(vec![panes.active().places(forward, MOST).into_iter().enumerate().map(row).collect()])
    }

    /// The icon of the open folder.
    pub(super) fn folder_sign(&self, path: &ItemPath, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let sign = div()
            .id("folder-sign")
            .debug_selector(|| "folder-sign".into())
            .role(Role::Image)
            .aria_label(t("window.folder"))
            .flex_none()
            .child(folder(px(24.), cx));
        self.drags_folder(Some(path), sign, cx)
    }

    /// Stands for the open folder itself: dragged, it takes the folder to another place or app.
    pub(super) fn drags_folder(
        &self,
        path: Option<&ItemPath>,
        element: Stateful<Div>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        // Windows would only make a link of a whole drive. In an archive and on a server it has no folder to take.
        let movable = path.filter(|path| path.parent().is_some() && self.folder_on_disk(cx).is_some()).cloned();
        let Some(path) = movable else { return element };
        let run = self.run.clone();
        let name = place_name(&Place::Folder(path.clone()), &self.sidebar.drives);
        element.on_drag(DraggedFolder, move |_, _, window, cx| {
            files::drag_files(vec![path.clone()], run.clone(), window, cx);
            window.defer(cx, |window, cx| _ = cx.stop_active_drag(window));
            cx.new(|_| DragLabel(name.clone().into()))
        })
    }
}

#[cfg(test)]
#[path = "../../tests/unit/window/travel.rs"]
mod tests;
