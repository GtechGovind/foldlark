//! The small menus of the stack: the folders beside one part of a line, and those a long line leaves out.

use backend_core::{
    items::ItemPath,
    navigation::{Place, address_parts, remote_path},
};
use backend_engine::drives::Inside;
use gpui::{
    AnyElement, ClickEvent, Context, DismissEvent, Entity, Focusable, IntoElement, ParentElement, Pixels, Point,
    Styled, Subscription, Task, Window, anchored, deferred, div, px,
};
use gpui_component::{
    Sizable,
    button::Button,
    menu::{PopupMenu, PopupMenuItem},
};

use crate::window::{MainWindow, words};
use crate::{
    app::Backend,
    ui::{
        controls::icon_button,
        icons,
        text::{t, t_with},
        theme::colors,
    },
};

/// Loads first, and then shows the menu. Dropping it cancels the load.
pub struct PlaceMenu {
    _load: Option<Task<()>>,
    open: Option<(Entity<PopupMenu>, Point<Pixels>, Subscription)>,
}

impl PlaceMenu {
    /// Drawn above everything else.
    pub fn element(&self) -> Option<AnyElement> {
        let (menu, at, _) = self.open.as_ref()?;
        Some(deferred(anchored().position(*at).snap_to_window().child(menu.clone())).into_any_element())
    }
}

/// One line of the menu: its name, its folder, and whether it is the one we are in.
type Line = (String, ItemPath, bool);

/// How far each folder of a path is moved to the right of the one it is in.
const STEP: f32 = 14.;

impl MainWindow {
    /// The arrow in front of a part.
    pub(in crate::window) fn beside_button(
        &self,
        at: usize,
        name: &str,
        folder: ItemPath,
        cx: &mut Context<Self>,
    ) -> Button {
        icon_button(("beside", at), "chevron-right", t_with("window.address.beside", name))
            .with_size(px(20.))
            .size(px(22.))
            .rounded(px(7.))
            .flex_none()
            .text_color(colors(cx).muted)
            // At the pointer, or below the arrow when a key pressed it.
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                cx.stop_propagation();
                this.show_beside(folder.clone(), event.position(), window, cx);
            }))
    }

    /// The three dots in a long line, for the folders between its two ends.
    pub(in crate::window) fn hidden_button(&self, hidden: Vec<ItemPath>, cx: &mut Context<Self>) -> Button {
        icon_button("left-out", "more", t_with("window.stack.left_out", hidden.len()))
            .with_size(px(22.))
            .w(px(34.))
            .h(px(24.))
            .rounded(px(7.))
            .bg(colors(cx).selected)
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                cx.stop_propagation();
                let name = |folder: &ItemPath| words::folder_name(folder, &this.sidebar.drives);
                let lines = hidden.iter().map(|folder| (name(folder), folder.clone(), false)).collect();
                this.open_place_menu(lines, STEP, false, event.position(), window, cx);
            }))
    }

    pub(in crate::window) fn show_beside(
        &mut self,
        folder: ItemPath,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(parent) = folder.parent().map(ToOwned::to_owned) else {
            let drives = &self.sidebar.drives;
            let lines = drives.iter().map(|drive| (words::drive_name(drive), drive.root.clone(), drive.root == folder));
            let servers = Backend::engine(cx).remote.servers().into_iter().map(|server| {
                let root = remote_path(&server.name, "");
                let is_here = root == folder;
                (server.name, root, is_here)
            });
            let lines = lines.chain(servers).collect();
            return self.open_place_menu(lines, 0., false, at, window, cx);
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
                    this.open_place_menu(lines.collect(), 0., has_more, at, window, cx);
                }
                Err(code) => this.tell(words::not_listed(code), window, cx),
            });
        });
        self.address.places = Some(PlaceMenu { _load: Some(load), open: None });
    }

    fn open_place_menu(
        &mut self,
        lines: Vec<Line>,
        step: f32,
        has_more: bool,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let run = self.run.clone();
        let menu = PopupMenu::build(window, cx, |menu, _, _| {
            let menu = menu.accessibility_label(t("window.address.menu")).max_h(px(420.)).scrollable(true);
            let menu = lines.into_iter().enumerate().fold(menu, |menu, (at, (name, folder, is_current))| {
                let run = run.clone();
                let label = name.clone();
                let row = move |_: &mut Window, cx: &mut gpui::App| {
                    let row = div().h(px(28.)).flex().items_center().gap(px(10.)).pl(px(step * at as f32));
                    row.child(icons::folder(px(20.), cx)).child(name.clone())
                };
                let item = PopupMenuItem::element(row).accessibility_label(label).checked(is_current);
                menu.item(item.on_click(move |_, window, cx| {
                    run(crate::app::Command::Go(Place::Folder(folder.clone())), window, cx);
                }))
            });
            if has_more { menu.separator().label(t("window.address.more")) } else { menu }
        });
        menu.focus_handle(cx).focus(window, cx);
        let closed = cx.subscribe_in(&menu, window, |this, _, _: &DismissEvent, window, cx| {
            this.address.places = None;
            this.focus_pane(window, cx);
            cx.notify();
        });
        self.address.places = Some(PlaceMenu { _load: None, open: Some((menu, at, closed)) });
        cx.notify();
    }
}
