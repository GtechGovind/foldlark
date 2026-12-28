//! The small menus of the stack: the folders beside one part of a line, and those a long line leaves out.

use std::{cell::Cell, rc::Rc};

use backend_core::{
    items::ItemPath,
    navigation::{Place, address_parts, remote_path},
};
use backend_engine::drives::Inside;
use gpui::{AnyElement, App, Context, IntoElement, ParentElement, Pixels, Point, Styled, Window, div, point, px};
use gpui_component::{ElementExt, Sizable, button::Button};

use crate::window::{MainWindow, words};
use crate::{
    app::{Backend, Command},
    menus::{self, Menu, Row},
    ui::{controls::icon_button, text::t_with, theme::colors},
};

/// One line of the menu: its name, its folder, and whether it is the one we are in.
type Line = (String, ItemPath, bool);

impl MainWindow {
    /// The arrow in front of a part.
    pub(in crate::window) fn beside_button(
        &self,
        at: usize,
        name: &str,
        folder: ItemPath,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let this = cx.weak_entity();
        let button = icon_button(("beside", at), "chevron-right", t_with("window.address.beside", name))
            .with_size(px(20.))
            .size(px(22.))
            .rounded(px(7.))
            .flex_none()
            .text_color(colors(cx).muted);
        with_place(button, move |at, window, cx| {
            // The window may be closing.
            let _ = this.update(cx, |this, cx| this.show_beside(folder.clone(), at, window, cx));
        })
    }

    /// The three dots in a long line, for the folders between its two ends.
    pub(in crate::window) fn hidden_button(&self, hidden: Vec<ItemPath>, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.weak_entity();
        let button = icon_button("left-out", "more", t_with("window.stack.left_out", hidden.len()))
            .with_size(px(22.))
            .w(px(34.))
            .h(px(24.))
            .rounded(px(7.));
        with_place(button, move |at, window, cx| {
            // The window may be closing.
            let _ = this.update(cx, |this, cx| {
                let name = |folder: &ItemPath| words::folder_name(folder, &this.sidebar.drives);
                let lines = hidden.iter().map(|folder| (name(folder), folder.clone(), false)).collect();
                this.open_place_menu(lines, false, at, window, cx);
            });
        })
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
        self.address.beside = Some(load);
    }

    /// Below its button, so that the line stays in sight.
    fn open_place_menu(
        &mut self,
        lines: Vec<Line>,
        has_more: bool,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.address.beside = None;
        let rows = lines.into_iter().map(|(name, folder, is_current)| {
            let row = Row::ask("folder", "window.address.menu", Command::Go(Place::Folder(folder)));
            Row { name: Some(name.into()), checked: is_current.then_some(true), ..row }
        });
        let more = has_more.then(|| Row::note("window.address.more"));
        let menu = Menu::new(vec![rows.collect(), more.into_iter().collect()]);
        menus::open_under(menu, at, self.run.clone(), window, cx);
    }
}

/// Makes this a button that knows where a menu below it starts.
fn with_place(button: Button, heard: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static) -> AnyElement {
    let below = Rc::new(Cell::new(Point::default()));
    let drawn = below.clone();
    let button = button.on_click(move |_, window, cx| {
        cx.stop_propagation();
        heard(below.get(), window, cx);
    });
    div()
        .flex_none()
        .on_prepaint(move |bounds, _, _| drawn.set(bounds.bottom_left() + point(px(0.), px(4.))))
        .child(button)
        .into_any_element()
}
