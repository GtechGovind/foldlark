//! The rows of the sidebar: fixed places, pins and drives.

use std::rc::Rc;

use backend_core::{
    actions::ActionId,
    items::{ItemKind, ItemPath},
    navigation::Place,
};
use backend_engine::{
    drives::{Drive, DriveKind, DriveState},
    home::{Pin, PinState},
    places::CloudRoot,
};
use gpui::{
    AnyElement, App, AppContext, Context, Div, FontWeight, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, SharedString, Stateful, StatefulInteractiveElement, Styled, Svg, Window, div,
    prelude::FluentBuilder, px,
};

use crate::window::{MainWindow, going::Step, tabs::bar::DragLabel, words};
use crate::{
    app::{Backend, Command},
    menus,
    menus::{Leaves, Tools},
    ui::{
        controls::{pressable, with_shortcut},
        icons::{file, folder, icon},
        text::{size, t, t_with},
        theme::{colors, shadow, sizes},
    },
};

/// A pin on its way to another position.
struct DraggedPin(ItemPath);

impl MainWindow {
    pub(in crate::window) fn place_row(
        &self,
        name: &'static str,
        label: &'static str,
        place: Place,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_here = self.is_here(&place);
        self.row(name, t(label).into(), t(label).into(), is_here, cx)
            .child(sign(name, is_here, cx))
            .child(row_name(t(label).into()))
            .map(|row| opens(row, place, cx))
            .into_any_element()
    }

    /// A pin without its menu and without dragging.
    pub(in crate::window) fn pin_link(&self, at: usize, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let Pin { path, kind, state } = self.sidebar.pins.get(at)?.clone();
        let colors = colors(cx);
        let is_folder = kind != ItemKind::File;
        let name = words::folder_name(&path, &self.sidebar.drives);
        let problem = match state {
            PinState::Ready => None,
            PinState::Offline => Some(t("window.pin.offline")),
            PinState::Gone => Some(t("window.pin.gone")),
        };
        let label = problem.map_or_else(|| name.clone(), |problem| format!("{name}, {problem}"));
        let is_here = is_folder && self.is_here(&Place::Folder(path.clone()));
        let row = self
            .row(("pin", at), label.into(), path.to_string_lossy().into_owned().into(), is_here, cx)
            .child(if is_folder {
                folder(px(20.), cx).into_any_element()
            } else {
                file(colors.document, px(20.), cx).into_any_element()
            })
            .child(row_name(name.into()))
            .children(problem.map(|problem| note(problem.into(), cx)))
            .when(problem.is_some(), |row| row.text_color(colors.muted));
        Some(if state == PinState::Gone {
            row.on_click(cx.listener(|this, _, window, cx| this.tell("window.pin.gone_long", window, cx)))
        } else if is_folder {
            opens(row, Place::Folder(path), cx)
        } else {
            row.on_click(cx.listener(move |this, _, window, cx| {
                this.sidebar.popup = None;
                this.run(Command::Open(vec![path.clone()]), window, cx);
            }))
        })
    }

    pub(in crate::window) fn pin_row(&self, at: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let item = self.sidebar.pins.get(at)?.path.clone();
        let raised = colors(cx).raised;
        let name = SharedString::from(words::folder_name(&item, &self.sidebar.drives));
        let row = self
            .pin_link(at, cx)?
            .on_drag(DraggedPin(item.clone()), move |_, _, _, cx| cx.new(|_| DragLabel(name.clone())))
            .drag_over::<DraggedPin>(move |style, _, _, _| style.bg(raised))
            .on_drop(cx.listener(move |this, dragged: &DraggedPin, window, cx| {
                this.move_pin(&dragged.0, at, window, cx);
            }));
        let row = right_click(row, cx, move |this, cx| {
            let (view, path) = (cx.weak_entity(), item.clone());
            let move_to = Rc::new(move |to, window: &mut Window, cx: &mut App| {
                // The window may be closing.
                let _ = view.update(cx, |this, cx| this.move_pin(&path, to, window, cx));
            });
            menus::pin_menu(&item, at, this.sidebar.pins.len(), move_to)
        });
        Some(row.into_any_element())
    }

    pub(in crate::window) fn cloud_row(&self, root: &CloudRoot, cx: &mut Context<Self>) -> AnyElement {
        let (name, folder) = (SharedString::from(&root.name), root.folder.clone());
        let place = Place::Folder(folder.clone());
        let is_here = self.is_here(&place);
        self.row(SharedString::from(format!("cloud-{name}")), name.clone(), name.clone(), is_here, cx)
            .child(sign("cloud", is_here, cx))
            .child(row_name(name))
            .map(|row| opens(row, place, cx))
            .map(|row| right_click(row, cx, move |_, _| menus::drive_menu(&folder, Leaves::Never, Tools::None)))
            .into_any_element()
    }

    pub(in crate::window) fn drive_row(&self, drive: &Drive, cx: &mut Context<Self>) -> AnyElement {
        let place = Place::Folder(drive.root.clone());
        let is_here = self.is_here(&place);
        let name = words::drive_name(drive);
        let state = match &drive.state {
            DriveState::Ready(volume) => Ok(volume.space),
            DriveState::Waiting => Err(t("window.drive.waiting")),
            DriveState::NotAnswering => Err(t("window.drive.not_answering")),
            DriveState::Unavailable(error) if error.code() == "drive_gone" => Err(t("window.drive.empty")),
            DriveState::Unavailable(error) if matches!(error.code(), "access_denied" | "locked") => {
                Err(t("window.drive.locked"))
            }
            DriveState::Unavailable(_) => Err(t("window.drive.unavailable")),
        };
        let facts = match state {
            Ok(space) => t_with("window.drive.space", size(space.free)).replacen("{total}", &size(space.total), 1),
            Err(problem) => problem.into(),
        };
        let end = match state {
            Ok(space) => {
                let is_shown = Backend::engine(cx).settings.read(|settings| settings.show_free_space);
                is_shown.then(|| size(space.free).into())
            }
            Err(problem) => Some(problem.into()),
        };
        let icon_name = match drive.kind {
            DriveKind::Network => "network",
            DriveKind::Removable => "usb",
            _ => "drive",
        };
        let id = SharedString::from(format!("drive-{}", drive.root.display()));
        self.row(id, format!("{name}, {facts}").into(), facts.into(), is_here, cx)
            .child(sign(icon_name, is_here, cx))
            .child(row_name(name.into()))
            .children(end.map(|end| note(end, cx)))
            .map(|row| opens(row, place, cx))
            .map(|row| {
                let (root, is_elsewhere) = (drive.root.clone(), drive.kind == DriveKind::Network);
                let tools = words::tools(drive, None);
                right_click(row, cx, move |_, cx| {
                    let leaves = match is_elsewhere {
                        true => Leaves::Disconnects,
                        false if Backend::engine(cx).drives.can_eject(&root) => Leaves::Ejects,
                        false => Leaves::Never,
                    };
                    menus::drive_menu(&root, leaves, tools)
                })
            })
            .into_any_element()
    }

    pub(in crate::window) fn settings_row(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let label = t("window.open_settings");
        let is_here = self.is_here(&Place::Settings);
        self.row("gear", label.into(), with_shortcut(label, ActionId::OpenSettings).into(), is_here, cx)
            .child(sign("gear", is_here, cx))
            .child(row_name(label.into()))
            .on_click(cx.listener(|this, _, window, cx| this.run_action(ActionId::OpenSettings, window, cx)))
    }

    /// Whether the active pane shows this place.
    pub(super) fn is_here(&self, place: &Place) -> bool {
        self.active_panes().is_some_and(|panes| panes.active().current().place == *place)
    }

    pub(super) fn row(
        &self,
        id: impl Into<gpui::ElementId>,
        label: SharedString,
        tooltip: SharedString,
        is_here: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let colors = colors(cx);
        let says_all = tooltip == label;
        let row = pressable(id, label, cx)
            .aria_selected(is_here)
            .h(px(36.))
            .flex_none()
            .gap(px(12.))
            // 12 with the line of the focus.
            .px(px(11.))
            .rounded(px(10.))
            .cursor_pointer()
            .font_weight(FontWeight(if is_here { 650. } else { 480. }))
            // What the row says itself needs no second time.
            .when(!says_all, |row| {
                row.tooltip(move |window, cx| gpui_component::tooltip::Tooltip::new(tooltip.clone()).build(window, cx))
            });
        match (is_here, self.sidebar.popup.is_some()) {
            (false, _) => row.hover(|row| row.bg(colors.raised)),
            (true, false) => row.bg(colors.panel).shadow(shadow(false, cx)),
            // The list of a small window has the panel colour itself.
            (true, true) => row.bg(colors.selected),
        }
    }
}

/// Opens this menu with the right button.
pub(super) fn right_click(
    row: Stateful<Div>,
    cx: &mut Context<MainWindow>,
    menu: impl Fn(&MainWindow, &mut Context<MainWindow>) -> menus::Menu + 'static,
) -> Stateful<Div> {
    row.on_mouse_down(
        MouseButton::Right,
        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
            // The empty part of the sidebar has a menu of its own.
            cx.stop_propagation();
            if !Backend::engine(cx).menus.are_allowed() {
                return;
            }
            menus::open(menu(this, cx), event.position, this.run.clone(), window, cx);
        }),
    )
}

/// Click opens the place here, and a middle click aside.
pub(super) fn opens(row: Stateful<Div>, place: Place, cx: &mut Context<MainWindow>) -> Stateful<Div> {
    let in_tab = place.clone();
    row.on_click(cx.listener(move |this, _, window, cx| {
        this.sidebar.popup = None;
        this.go_to(Step::To(place.clone()), window, cx);
        this.focus_pane(window, cx);
        cx.notify();
    }))
    .on_mouse_up(
        MouseButton::Middle,
        cx.listener(move |this, _, window, cx| this.run(Command::GoAside(in_tab.clone()), window, cx)),
    )
}

/// The icon in front of a row.
pub(super) fn sign(name: &'static str, is_here: bool, cx: &Context<MainWindow>) -> Svg {
    let colors = colors(cx);
    icon(name, px(20.)).text_color(if is_here { colors.accent_text } else { colors.text })
}

pub(super) fn row_name(name: SharedString) -> Div {
    div().flex_1().min_w_0().truncate().child(name)
}

/// A few letters at the end of a row, such as the free space.
pub(super) fn note(text: SharedString, cx: &Context<MainWindow>) -> Div {
    div()
        .flex_none()
        .text_size(px(sizes(cx).text - 2.))
        .font_weight(FontWeight(480.))
        .text_color(colors(cx).muted)
        .child(text)
}
