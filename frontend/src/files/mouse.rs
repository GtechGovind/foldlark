//! The mouse in the list: clicks, the selection box, and when a drag starts.

use gpui::{
    Bounds, Context, Entity, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    ScrollEvent, Window, point, px,
};

use super::{
    FolderView, ICONS,
    drag::Over,
    header::{Resize, SIDE},
    items::{PAD, ROW},
    lines::Line,
    right_drag::DropMenu,
    select_box::SelectionBox,
};
use crate::app::Command;
use backend_core::{actions::ActionId, navigation::Place};

/// A press that moves less than this is still a click.
const DRAG_FROM: f32 = 5.;
/// How much one notch of the wheel changes the icons.
const NOTCH: f32 = 1.12;

/// What the mouse is doing in this pane.
#[derive(Default)]
pub struct Pointer {
    pub press: Option<Press>,
    pub boxed: Option<SelectionBox>,
    pub resize: Option<Resize>,
    /// Files held over this pane.
    pub over: Option<Over>,
    pub menu: Option<DropMenu>,
}

pub struct Press {
    pub at: Point<Pixels>,
    button: MouseButton,
    /// Moving on drags files. Otherwise it draws a box.
    on_item: bool,
    pub keep: bool,
    /// The row to select when the button is let go without a drag.
    pub then_click: Option<(usize, Modifiers)>,
}

impl FolderView {
    pub(super) fn in_a_row(&self) -> usize {
        self.icons.map_or(1, |icon| (((self.width - 2. * PAD - self.gutter()) / (icon + 40.)) as usize).max(1))
    }

    /// Tiles share the width evenly, so there is no ragged edge.
    pub(super) fn tile_width(&self) -> f32 {
        ((self.width - 2. * PAD - self.gutter()) / self.in_a_row() as f32).max(1.)
    }

    pub(super) fn row_height(&self) -> f32 {
        self.icons.map_or(ROW, |icon| icon + 66.)
    }

    /// The first item on screen stays there when another number of icons fits.
    pub(super) fn set_width(&mut self, width: f32) {
        self.keep_first_row(|this| this.width = width);
    }

    /// Makes the icons larger or smaller.
    pub(super) fn zoom(&mut self, by: f32, cx: &mut Context<Self>) {
        self.keep_first_row(|this| {
            this.icons = this.icons.map(|icon| (icon * by).clamp(ICONS[0], ICONS[2]));
            this.last_icons = this.icons.unwrap_or(this.last_icons);
        });
        cx.notify();
    }

    pub(super) fn show_icons(&mut self, icons: Option<f32>, cx: &mut Context<Self>) {
        self.keep_first_row(|this| this.icons = icons);
        cx.notify();
    }

    fn keep_first_row(&mut self, change: impl FnOnce(&mut Self)) {
        let top = (self.scrolled() / self.row_height()) as usize;
        let first = self.rows_from(top).start;
        change(self);
        // At the very top, the title stays in view as well.
        self.scroll_to(if top == 0 { 0. } else { self.line_of(first) as f32 * self.row_height() });
    }

    pub(super) fn list_bounds(&self) -> Bounds<Pixels> {
        self.scroll.0.borrow().base_handle.bounds()
    }

    /// From a point in the window to a point in the whole content.
    pub(super) fn in_content(&self, at: Point<Pixels>) -> Point<Pixels> {
        at - self.list_bounds().origin - point(px(PAD), px(PAD)) + point(px(0.), px(self.scrolled()))
    }

    /// The row at a point in the window, and whether it is on its name or icon.
    pub(super) fn row_at(&self, at: Point<Pixels>) -> Option<(usize, bool)> {
        let bounds = self.list_bounds();
        if !bounds.contains(&at) || self.rows.visible.is_empty() {
            return None;
        }
        let at = self.in_content(at);
        let (x, y) = (f32::from(at.x), f32::from(at.y));
        if x < 0. || y < 0. {
            return None;
        }
        let Some(Line::Items(rows)) = self.line((y / self.row_height()) as usize) else { return None };
        let x = x - self.gutter();
        if x < 0. {
            return None;
        }
        let column = if self.icons.is_some() { (x / self.tile_width()) as usize } else { 0 };
        let row = rows.start + column;
        if row >= rows.end {
            return None;
        }
        if self.icons.is_some() {
            let edge = |position: f32, size: f32| (4. ..size - 4.).contains(&(position % size));
            return (edge(x, self.tile_width()) && edge(y, self.row_height())).then_some((row, true));
        }
        Some((row, x < SIDE + self.name_width()))
    }

    pub(super) fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(event.button, MouseButton::Left | MouseButton::Right) {
            return;
        }
        self.end_rename(window, cx);
        self.focus(window, cx);
        self.restore = None;
        self.awaited = None;
        let keys = event.modifiers;
        let is_left = event.button == MouseButton::Left;
        let mut press =
            Press { at: event.position, button: event.button, on_item: false, keep: keys.control, then_click: None };
        let Some((row, on_name)) = self.row_at(event.position) else {
            if !keys.control && !keys.shift {
                self.selection.clear();
                self.selection_changed(cx);
            }
            self.pointer.press = Some(press);
            return;
        };
        let is_selected = self.selection.is_selected(self.rows.visible[row]);
        // When the rows moved between the two clicks, another item is here now, and this is its first click.
        if is_left && event.click_count == 2 && !keys.modified() && is_selected {
            // Items in the bin have to be restored first.
            if self.place != Place::RecycleBin {
                self.ask(Command::Action(ActionId::Open), window, cx);
            }
            return;
        }
        press.on_item = on_name || is_selected;
        if is_selected && !(is_left && keys.shift) {
            // Dragging one of several selected items takes all of them, so wait and see.
            press.then_click = is_left.then_some((row, keys));
        } else {
            self.click(row, if is_left { keys } else { Modifiers::default() });
            self.selection_changed(cx);
        }
        self.pointer.press = Some(press);
    }

    fn click(&mut self, row: usize, keys: Modifiers) {
        let visible = &self.rows.visible;
        match (keys.shift, keys.control) {
            (true, keep) => self.selection.range(visible, row, keep),
            (false, true) => self.selection.toggle(visible, row),
            (false, false) => self.selection.click(visible, row),
        }
    }

    /// Hears the mouse in the whole window, but only does something for this pane.
    pub(super) fn follow_mouse(view: &Entity<Self>, window: &mut Window) {
        let (moved, let_go, zoomed) = (view.clone(), view.clone(), view.clone());
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase.bubble() {
                moved.update(cx, |this, cx| this.mouse_moved(event, window, cx));
            }
        });
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if phase.bubble() {
                let_go.update(cx, |this, cx| this.mouse_up(event, window, cx));
            }
        });
        // Before the rows see it, or they would scroll as well.
        window.on_mouse_event(move |event: &ScrollEvent, phase, _, cx| {
            let this = zoomed.read(cx);
            if !phase.capture() || !this.is_over_list(event.position) {
                return;
            }
            let is_zoom = event.modifiers.control && this.icons.is_some();
            if this.restore.is_some() {
                // The user has moved on from the old place.
                zoomed.update(cx, |this, _| this.restore = None);
            }
            if is_zoom {
                let notches = f32::from(event.delta.pixel_delta(px(20.)).y) / 60.;
                zoomed.update(cx, |this, cx| this.zoom(NOTCH.powf(notches), cx));
                cx.stop_propagation();
            }
        });
    }

    fn mouse_moved(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.pointer.resize.is_some() {
            return match event.pressed_button {
                Some(_) => self.resize_column(event.position.x, cx),
                None => self.pointer.resize = None,
            };
        }
        self.right_drag_moved(event, window, cx);
        if self.pointer.boxed.is_some() {
            // The button was let go where we could not see it.
            if event.pressed_button.is_none() {
                return self.end_box(cx);
            }
            return self.move_box(event.position, cx);
        }
        let Some(press) = &self.pointer.press else { return };
        if event.pressed_button != Some(press.button) {
            self.pointer.press = None;
            return;
        }
        let moved = event.position - press.at;
        if f32::from(moved.x).hypot(f32::from(moved.y)) < DRAG_FROM {
            return;
        }
        let Some(press) = self.pointer.press.take() else { return };
        match (press.on_item, press.button) {
            (true, MouseButton::Left) => self.drag_out(window, cx),
            (true, _) => self.start_right_drag(cx),
            (false, MouseButton::Left) => self.start_box(&press, event.position, window, cx),
            (false, _) => {}
        }
    }

    fn mouse_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.pointer.resize = None;
        if self.pointer.boxed.is_some() {
            return self.end_box(cx);
        }
        if event.button == MouseButton::Right && self.right_dropped(event, window, cx) {
            return;
        }
        let Some(press) = self.pointer.press.take().filter(|press| press.button == event.button) else { return };
        if let Some((row, keys)) = press.then_click {
            self.click(row, keys);
            self.selection_changed(cx);
        }
        if press.button == MouseButton::Right {
            self.ask(Command::ShowMenu(event.position), window, cx);
        }
    }
}
