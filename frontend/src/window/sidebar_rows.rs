//! The rows of the sidebar: fixed places, pins and drives.

use backend_core::{
    actions::ActionId,
    items::{ItemKind, ItemPath},
    navigation::Place,
};
use backend_engine::{
    drives::{Drive, DriveState, Space},
    home::{Pin, PinState},
};
use gpui::{
    AnyElement, AppContext, Context, Div, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString,
    Stateful, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px, relative,
};
use gpui_component::menu::{ContextMenuExt, PopupMenuItem};

use super::{MainWindow, going::Step, tab_bar::DragLabel, words};
use crate::{
    app::Command,
    ui::{
        controls::{pressable, with_shortcut},
        icons::{file, folder, icon},
        text::{size, t, t_with},
        theme::colors,
    },
};

/// A pin on its way to another position.
struct DraggedPin(ItemPath);

impl MainWindow {
    pub(super) fn place_row(
        &self,
        name: &'static str,
        label: &'static str,
        place: Place,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_here = self.is_here(&place);
        let colors = colors(cx);
        let color = if is_here { colors.accent_text } else { colors.muted };
        row(name, t(label).into(), t(label).into(), is_here, cx)
            .child(icon(name, px(17.)).text_color(color))
            .child(row_name(t(label).into()))
            .map(|row| opens(row, place, cx))
            .into_any_element()
    }

    pub(super) fn pin_row(&self, at: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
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
        let (item, drag_name) = (path.clone(), SharedString::from(name.clone()));
        let row = row(("pin", at), label.into(), path.to_string_lossy().into_owned().into(), is_here, cx)
            .child(if is_folder {
                folder(px(17.), cx).into_any_element()
            } else {
                file(colors.document, px(17.)).into_any_element()
            })
            .child(row_name(name.into()))
            .children(problem.map(note))
            .when(problem.is_some(), |row| row.text_color(colors.muted))
            .on_drag(DraggedPin(path.clone()), move |_, _, _, cx| cx.new(|_| DragLabel(drag_name.clone())))
            .drag_over::<DraggedPin>(move |style, _, _, _| style.bg(colors.raised))
            .on_drop(cx.listener(move |this, dragged: &DraggedPin, window, cx| {
                this.move_pin(&dragged.0, at, window, cx);
            }));
        let row = if state == PinState::Gone {
            row.on_click(cx.listener(|this, _, window, cx| this.tell("window.pin.gone_long", window, cx)))
        } else if is_folder {
            opens(row, Place::Folder(path), cx)
        } else {
            row.on_click(cx.listener(move |this, _, window, cx| {
                this.run(Command::Open(vec![path.clone()]), window, cx);
            }))
        };
        let (this, last) = (cx.weak_entity(), self.sidebar.pins.len() - 1);
        let menu = move |menu, _: &mut gpui::Window, _: &mut Context<gpui_component::menu::PopupMenu>| {
            let entry = |label, change: fn(&mut Self, &ItemPath, usize, &mut gpui::Window, &mut Context<Self>)| {
                let (this, item) = (this.clone(), item.clone());
                PopupMenuItem::new(t(label)).on_click(move |_, window, cx| {
                    // The window may be closing.
                    let _ = this.update(cx, |this, cx| change(this, &item, at, window, cx));
                })
            };
            let menu: gpui_component::menu::PopupMenu = menu;
            menu.item(
                entry("window.move_up", |this, item, at, window, cx| {
                    this.move_pin(item, at.saturating_sub(1), window, cx);
                })
                .disabled(at == 0),
            )
            .item(
                entry("window.move_down", |this, item, at, window, cx| this.move_pin(item, at + 1, window, cx))
                    .disabled(at == last),
            )
            .item(entry("window.unpin", |this, item, _, window, cx| this.unpin(item, window, cx)))
        };
        Some(row.context_menu(menu).into_any_element())
    }

    pub(super) fn drive_row(&self, drive: &Drive, cx: &mut Context<Self>) -> AnyElement {
        let colors = colors(cx);
        let place = Place::Folder(drive.root.clone());
        let is_here = self.is_here(&place);
        let name = words::drive_name(drive);
        let state = match &drive.state {
            DriveState::Ready(volume) => Ok(volume.space),
            DriveState::Waiting => Err(t("window.drive.waiting")),
            DriveState::NotAnswering => Err(t("window.drive.not_answering")),
            DriveState::Unavailable(error) if error.code() == "drive_gone" => Err(t("window.drive.empty")),
            DriveState::Unavailable(error) if error.code() == "access_denied" => Err(t("window.drive.locked")),
            DriveState::Unavailable(_) => Err(t("window.drive.unavailable")),
        };
        let facts = match state {
            Ok(space) => space_text(space),
            Err(problem) => problem.into(),
        };
        let icon_name = if drive.kind == backend_engine::drives::DriveKind::Network { "network" } else { "drive" };
        let color = if is_here { colors.accent_text } else { colors.muted };
        let id = SharedString::from(format!("drive-{}", drive.root.display()));
        row(id, format!("{name}, {facts}").into(), facts.into(), is_here, cx)
            .child(icon(icon_name, px(17.)).text_color(color))
            .child(row_name(name.into()))
            .child(match state {
                Ok(space) => meter(space, colors.raised, colors.accent).into_any_element(),
                Err(problem) => note(problem).text_color(colors.muted).into_any_element(),
            })
            .map(|row| opens(row, place, cx))
            .into_any_element()
    }

    /// Whether the active pane shows this place.
    fn is_here(&self, place: &Place) -> bool {
        self.active_panes().is_some_and(|panes| panes.active().current().place == *place)
    }
}

/// A row that runs an action instead of opening a place.
pub(super) fn action_row(
    name: &'static str,
    label: &'static str,
    action: ActionId,
    cx: &Context<MainWindow>,
) -> Stateful<Div> {
    row(name, t(label).into(), with_shortcut(t(label), action).into(), false, cx)
        .child(icon(name, px(17.)).text_color(colors(cx).muted))
        .child(row_name(t(label).into()))
        .on_click(cx.listener(move |this, _, window, cx| this.run_action(action, window, cx)))
}

/// Click opens the place here, and a middle click in a new tab.
fn opens(row: Stateful<Div>, place: Place, cx: &mut Context<MainWindow>) -> Stateful<Div> {
    let in_tab = place.clone();
    row.on_click(cx.listener(move |this, _, window, cx| {
        this.go_to(Step::To(place.clone()), window, cx);
        this.focus_pane(window, cx);
    }))
    .on_mouse_up(
        MouseButton::Middle,
        cx.listener(move |this, _, window, cx| this.run(Command::GoInNewTab(in_tab.clone()), window, cx)),
    )
}

fn row(
    id: impl Into<gpui::ElementId>,
    label: SharedString,
    tooltip: SharedString,
    is_here: bool,
    cx: &Context<MainWindow>,
) -> Stateful<Div> {
    let colors = colors(cx);
    pressable(id, label, cx)
        .aria_selected(is_here)
        .h(px(34.))
        .flex_none()
        .gap(px(10.))
        .px(px(9.))
        .rounded(px(7.))
        .text_size(px(13.5))
        .cursor_pointer()
        .tooltip(move |window, cx| gpui_component::tooltip::Tooltip::new(tooltip.clone()).build(window, cx))
        .map(|row| {
            if is_here {
                row.bg(colors.selected).font_weight(gpui::FontWeight(600.))
            } else {
                row.hover(|row| row.bg(colors.raised))
            }
        })
}

fn row_name(name: SharedString) -> Div {
    div().flex_1().min_w_0().truncate().child(name)
}

/// A short word at the end of a row that cannot show more.
fn note(text: &'static str) -> Div {
    div().flex_none().text_size(px(12.)).child(text)
}

/// How full a drive is.
fn meter(space: Space, empty: gpui::Rgba, full: gpui::Rgba) -> Div {
    let used = space.total.saturating_sub(space.free) as f32 / space.total.max(1) as f32;
    div()
        .flex_none()
        .w(px(44.))
        .h(px(5.))
        .rounded(px(3.))
        .overflow_hidden()
        .bg(empty)
        .child(div().h_full().w(relative(used)).bg(full))
}

fn space_text(space: Space) -> String {
    t_with("window.drive.space", size(space.free)).replacen("{total}", &size(space.total), 1)
}
