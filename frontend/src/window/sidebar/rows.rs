//! The rows of the sidebar: fixed places, pins and drives.

use std::rc::Rc;

use backend_core::{
    actions::ActionId,
    items::{ItemKind, ItemPath},
    navigation::Place,
    organise::{List, Listed},
};
use backend_engine::{
    drives::{Drive, DriveKind, DriveState},
    home::{Pin, PinState},
    places::CloudRoot,
};
use gpui::{
    AnyElement, App, AppContext, Context, Div, FontWeight, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px, relative,
};

use super::groups;
use crate::window::{MainWindow, going::Step, tabs::bar::DragLabel, words};
use crate::{
    app::{Backend, Command},
    files::file_icon,
    menus::{self, Leaves, Tools},
    tools,
    ui::{
        controls::{pressable, with_shortcut},
        icons::{Icon, folder, icon},
        text::{number, size, t, t_with},
        theme::{colors, shadow, sizes},
        touch,
    },
};

/// The actions of the first pins, in their order.
pub(in crate::window) const OPEN_PIN: [ActionId; 9] = [
    ActionId::OpenPin1,
    ActionId::OpenPin2,
    ActionId::OpenPin3,
    ActionId::OpenPin4,
    ActionId::OpenPin5,
    ActionId::OpenPin6,
    ActionId::OpenPin7,
    ActionId::OpenPin8,
    ActionId::OpenPin9,
];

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
        let Pin { path, kind, state, .. } = self.sidebar.pins.get(at)?.clone();
        let colors = colors(cx);
        let is_folder = kind != ItemKind::File;
        let name = words::folder_name(&path, &self.sidebar.drives);
        let problem = match state {
            PinState::Ready => None,
            PinState::Offline => Some(t("window.pin.offline")),
            PinState::Gone => Some(t("window.pin.gone")),
        };
        let label = problem.map_or_else(|| name.clone(), |problem| format!("{name}, {problem}"));
        let path_text = path.to_string_lossy();
        let tooltip =
            OPEN_PIN.get(at).map_or_else(|| path_text.to_string(), |open| with_shortcut(&path_text, *open, cx));
        let is_here = is_folder && self.is_here(&Place::Folder(path.clone()));
        let row = self
            .row(("pin", at), label.into(), tooltip.into(), is_here, cx)
            .child(if is_folder { folder(px(20.), cx).into_any_element() } else { file_icon(&path, 20., cx) })
            .child(row_name(name.into()))
            .children(problem.map(|problem| note(problem.into(), cx)))
            .when(problem.is_some(), |row| row.text_color(colors.muted));
        Some(if is_folder && state != PinState::Gone {
            opens(row, Place::Folder(path), cx)
        } else {
            row.on_click(cx.listener(move |this, _, window, cx| this.open_pin(at, window, cx)))
        })
    }

    /// Opens the pin at this place, counted from 0.
    pub(in crate::window) fn open_pin(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Pin { path, kind, state, .. }) = self.sidebar.pins.get(at).cloned() else { return };
        if state == PinState::Gone {
            return self.tell("window.pin.gone_long", window, cx);
        }
        self.sidebar.popup = None;
        if kind == ItemKind::File {
            return self.run(Command::Open(vec![path]), window, cx);
        }
        self.go_to(Step::To(Place::Folder(path)), window, cx);
        self.focus_pane(window, cx);
        cx.notify();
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
            let regroup = groups::regroup(cx.weak_entity(), item.clone());
            let own = this.sidebar.pins.get(at).and_then(|pin| pin.group.clone());
            menus::pin_menu(&item, at, this.sidebar.pins.len(), move_to, menus::groups(this.groups(), own, regroup))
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
            .map(|row| match end {
                Some(end) if state.is_ok() => row.child(name_and_end(name.into(), note(end, cx), cx)),
                end => row.child(row_name(name.into())).children(end.map(|end| note(end, cx))),
            })
            .map(|row| opens(row, place, cx))
            .map(|row| {
                let drive = drive.clone();
                right_click(row, cx, move |_, cx| menu_of(&drive, cx))
            })
            .into_any_element()
    }

    /// A tag, a collection or a saved search.
    pub(in crate::window) fn list_row(&self, list: &List, cx: &mut Context<Self>) -> AnyElement {
        let place = Place::List(Listed::Saved(list.id));
        let is_here = self.is_here(&place);
        let name = SharedString::from(list.name.clone());
        let count = tools::now(cx).items_of(list.id).count();
        let label = format!("{name}, {}", tools::count(count));
        let list = list.clone();
        self.row(("list", list.id.0 as usize), label.into(), name.clone(), is_here, cx)
            .child(tools::sign(&list, 20., cx))
            .child(row_name(name))
            .child(note(number(count).into(), cx))
            .map(|row| opens(row, place, cx))
            .map(|row| right_click(row, cx, move |_, _| tools::list_menu(&list)))
            .into_any_element()
    }

    pub(in crate::window) fn settings_row(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let label = t("window.open_settings");
        let is_here = self.is_here(&Place::Settings);
        self.row("gear", label.into(), with_shortcut(label, ActionId::OpenSettings, cx).into(), is_here, cx)
            .child(sign("gear", is_here, cx))
            .child(row_name(label.into()))
            .on_click(cx.listener(|this, _, window, cx| this.run_action(ActionId::OpenSettings, window, cx)))
    }

    /// Whether the active pane shows this place.
    pub(super) fn is_here(&self, place: &Place) -> bool {
        self.active_panes().is_some_and(|panes| panes.active().current().place == *place)
    }

    pub(in crate::window) fn row(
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
            .h(px(touch::target(36.)))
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

/// The menu of a drive. Whether it can be ejected is asked only now.
pub(super) fn menu_of(drive: &Drive, cx: &App) -> menus::Menu {
    let can_eject = drive.kind != DriveKind::Network && Backend::engine(cx).drives.can_eject(&drive.root);
    menus::drive_menu(&drive.root, words::leaves(drive.kind, can_eject), words::tools(drive, None))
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
pub(in crate::window) fn sign(name: &'static str, is_here: bool, cx: &Context<MainWindow>) -> Icon {
    let colors = colors(cx);
    icon(name, px(20.)).text_color(if is_here { colors.accent_text } else { colors.text })
}

pub(in crate::window) fn row_name(name: SharedString) -> Div {
    div().flex_1().min_w_0().truncate().child(name)
}

/// A name and what stands at the end of its row. When there is no room for both, the end goes before the name is cut.
pub(in crate::window) fn name_and_end(name: SharedString, end: Div, cx: &App) -> Div {
    div()
        .flex_1()
        .min_w_0()
        // It moves into a second line, which is out of sight.
        .h(px((sizes(cx).text * 1.35).ceil()))
        .line_height(relative(1.35))
        .overflow_hidden()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .child(div().max_w_full().truncate().child(name))
        .child(end.pl(px(8.)))
}

/// A few letters at the end of a row, such as the free space.
pub(in crate::window) fn note(text: SharedString, cx: &Context<MainWindow>) -> Div {
    div()
        .flex_none()
        .text_size(px(sizes(cx).text - 2.))
        .font_weight(FontWeight(480.))
        .text_color(colors(cx).muted)
        .child(text)
}
