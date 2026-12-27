//! The small menu of the address bar: the folders beside one part of the path.

use backend_core::{
    items::ItemPath,
    navigation::{Place, address_parts},
};
use backend_engine::drives::Inside;
use gpui::{
    AnyElement, ClickEvent, Context, DismissEvent, Entity, Focusable, IntoElement, ParentElement, Pixels, Point,
    Styled, Subscription, Task, Window, anchored, deferred, px,
};
use gpui_component::{
    Sizable,
    button::Button,
    menu::{PopupMenu, PopupMenuItem},
};

use super::{MainWindow, words};
use crate::{
    app::Backend,
    ui::{
        controls::{component_icon, icon_button},
        text::{t, t_with},
    },
};

/// Loads first, and then shows the menu. Dropping it cancels the load.
pub struct PlaceMenu {
    _load: Option<Task<()>>,
    open: Option<(Entity<PopupMenu>, Point<Pixels>, Subscription)>,
}

impl PlaceMenu {
    pub fn element(&self) -> Option<AnyElement> {
        let (menu, at, _) = self.open.as_ref()?;
        Some(deferred(anchored().position(*at).snap_to_window().child(menu.clone())).into_any_element())
    }
}

/// One line of the menu: its name, its folder, and whether it is the one we are in.
type Line = (String, ItemPath, bool);

impl MainWindow {
    /// The arrow in front of a part.
    pub(super) fn beside_button(&self, at: usize, name: &str, folder: ItemPath, cx: &mut Context<Self>) -> Button {
        icon_button(("beside", at), "chevron-right", t_with("window.address.beside", name))
            .with_size(px(16.))
            .size(px(28.))
            .flex_none()
            // At the pointer, or below the arrow when a key pressed it.
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.show_beside(folder.clone(), event.position(), window, cx);
            }))
    }

    pub(super) fn show_beside(
        &mut self,
        folder: ItemPath,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(parent) = folder.parent().map(ToOwned::to_owned) else {
            let drives = &self.sidebar.drives;
            let lines = drives.iter().map(|drive| (words::drive_name(drive), drive.root.clone(), drive.root == folder));
            let lines = lines.collect();
            return self.open_place_menu(lines, false, at, window, cx);
        };
        let engine = Backend::engine(cx);
        let show_hidden = engine.settings.read(|settings| settings.show_hidden);
        let Ok(load) = engine.drives.folders_in(parent, show_hidden) else {
            return self.tell("window.busy", window, cx);
        };
        let load = cx.spawn_in(window, async move |this, cx| {
            let Some(inside) = load.next().await else { return };
            // The window may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| match inside {
                Ok(Inside { folders, has_more }) => {
                    let name =
                        |folder: &ItemPath| address_parts(folder).pop().map(|part| part.name).unwrap_or_default();
                    let lines = folders.into_iter().map(|beside| (name(&beside), beside.clone(), beside == folder));
                    this.open_place_menu(lines.collect(), has_more, at, window, cx);
                }
                Err(code) => this.tell(words::not_listed(code), window, cx),
            });
        });
        self.address.beside = Some(PlaceMenu { _load: Some(load), open: None });
    }

    fn open_place_menu(
        &mut self,
        lines: Vec<Line>,
        has_more: bool,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let run = self.run.clone();
        let menu = PopupMenu::build(window, cx, |menu, _, _| {
            let menu = menu.accessibility_label(t("window.address.menu")).max_h(px(420.)).scrollable(true);
            let menu = lines.into_iter().fold(menu, |menu, (name, folder, is_current)| {
                let run = run.clone();
                menu.item(PopupMenuItem::new(name).icon(component_icon("folder")).checked(is_current).on_click(
                    move |_, window, cx| run(crate::app::Command::Go(Place::Folder(folder.clone())), window, cx),
                ))
            });
            if has_more { menu.separator().label(t("window.address.more")) } else { menu }
        });
        menu.focus_handle(cx).focus(window, cx);
        let closed = cx.subscribe_in(&menu, window, |this, _, _: &DismissEvent, window, cx| {
            this.address.beside = None;
            this.focus_pane(window, cx);
            cx.notify();
        });
        self.address.beside = Some(PlaceMenu { _load: None, open: Some((menu, at, closed)) });
        cx.notify();
    }
}
