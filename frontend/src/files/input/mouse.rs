//! The mouse in the list: clicks, the selection box, and when a drag starts.

use gpui::{
    Bounds, Context, Entity, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PinchEvent, Pixels,
    Point, ScrollEvent, Window, point, px,
};

use crate::app::Command;
use crate::files::{
    FolderView, draw::header::Resize, input::drag::Over, input::pen::Pen, input::select_box::SelectionBox, lines::Line,
    sizes::SIDE,
};
use crate::ui::touch;
use backend_core::{actions::ActionId, navigation::Place};
use backend_engine::shell::is_pen;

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
    pub pen: Pen,
}

pub struct Press {
    pub at: Point<Pixels>,
    button: MouseButton,
    /// Moving on drags files. Otherwise it draws a box.
    on_item: bool,
    pub keep: bool,
    /// The row to select when the button is let go without a drag.
    pub then_click: Option<(usize, Modifiers)>,
    /// One click opens, and this one was on a name.
    pub then_open: bool,
}

impl FolderView {
    pub(in crate::files) fn list_bounds(&self) -> Bounds<Pixels> {
        self.scroll.0.borrow().base_handle.bounds()
    }

    /// How far the content has gone to the left and up.
    pub(in crate::files) fn offset(&self) -> Point<Pixels> {
        let scrolled = px(self.scrolled());
        if self.is_sideways() { point(scrolled, px(0.)) } else { point(px(0.), scrolled) }
    }

    /// From a point in the window to a point in the whole content.
    pub(in crate::files) fn in_content(&self, at: Point<Pixels>) -> Point<Pixels> {
        at - self.list_bounds().origin - point(px(self.left()), px(self.top())) + self.offset()
    }

    /// The row at a point in the window, and whether it is on its name or icon.
    pub(in crate::files) fn row_at(&self, at: Point<Pixels>) -> Option<(usize, bool)> {
        let bounds = self.list_bounds();
        if !bounds.contains(&at) || self.rows.visible.is_empty() {
            return None;
        }
        let place = self.in_content(at);
        let (x, y) = (f32::from(place.x), f32::from(place.y));
        if x < 0. || y < 0. {
            return None;
        }
        let height = self.line_height();
        let Some(Line::Items { rows, above }) = self.line(self.line_at(place)?) else { return None };
        let column = if self.is_grid() { (x / self.tile_step()) as usize } else { 0 };
        let row = rows.start + column;
        if row >= rows.end {
            return None;
        }
        if let Some(tile) = self.grid() {
            // Between the tiles is empty space.
            let is_on_it = x % self.tile_step() < tile.width && y % height + above as f32 * height < tile.height;
            return is_on_it.then_some((row, true));
        }
        Some((row, self.is_sideways() || x < SIDE + self.name_width()))
    }

    pub(in crate::files) fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.pen_left(cx);
        match event.button {
            MouseButton::Left | MouseButton::Right => {}
            MouseButton::Middle => return self.open_aside(event.position, window, cx),
            MouseButton::Navigate(_) => return,
        }
        self.end_rename(window, cx);
        self.focus(window, cx);
        self.restore = None;
        self.awaited = None;
        let is_left = event.button == MouseButton::Left;
        let mut keys = event.modifiers;
        // A finger has no Ctrl key.
        keys.control |= is_left && touch::selects_several();
        let mut press = Press {
            at: event.position,
            button: event.button,
            on_item: false,
            keep: keys.control,
            then_click: None,
            then_open: false,
        };
        let Some((row, on_name)) = self.row_at(event.position) else {
            if !keys.control && !keys.shift {
                self.selection.clear();
                self.selection_changed(cx);
            }
            if self.chosen.empty_goes_up && is_left && event.click_count == 2 && !keys.modified() {
                return self.ask(Command::Action(ActionId::GoUp), window, cx);
            }
            self.pointer.press = Some(press);
            return;
        };
        let is_selected = self.selection.is_selected(self.rows.visible[row]);
        let opens = self.chosen.one_click && is_left && on_name && !keys.modified() && self.place != Place::RecycleBin;
        if opens && event.click_count > 1 {
            // The first click has opened it already.
            return;
        }
        press.then_open = opens;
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

    /// A folder under the wheel opens in a tab or window of its own.
    fn open_aside(&self, at: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        let item = self.row_at(at).map(|(row, _)| self.rows.visible[row]);
        if let Some(item) = item.filter(|&item| self.is_folder(item) || self.is_archive(item))
            && matches!(self.place, Place::Folder(_) | Place::List(_))
            && let Some(folder) = self.path(item)
        {
            self.ask(Command::GoAside(Place::Folder(folder)), window, cx);
        }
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
    pub(in crate::files) fn follow_mouse(view: &Entity<Self>, window: &mut Window) {
        let (moved, let_go, zoomed, pinched) = (view.clone(), view.clone(), view.clone(), view.clone());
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
        window.on_mouse_event(move |event: &PinchEvent, phase, _, cx| {
            let this = pinched.read(cx);
            if phase.capture() && this.icons().is_some() && this.is_over_list(event.position) && event.delta != 0. {
                // The icons grow as much as the fingers move apart.
                pinched.update(cx, |this, cx| this.zoom((1. + event.delta).max(0.1), cx));
                cx.stop_propagation();
            }
        });
        // Before the rows see it, or they would scroll as well.
        window.on_mouse_event(move |event: &ScrollEvent, phase, _, cx| {
            let this = zoomed.read(cx);
            if !phase.capture() || !this.is_over_list(event.position) {
                return;
            }
            let is_zoom = event.modifiers.control && this.icons().is_some();
            if this.restore.is_some() {
                // The user has moved on from the old place.
                zoomed.update(cx, |this, _| this.restore = None);
            }
            if is_zoom {
                zoomed.update(cx, |this, cx| this.zoom(touch::zoom_of(event, NOTCH), cx));
                cx.stop_propagation();
            }
        });
    }

    fn mouse_moved(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.pen_moved(event.position, event.pressed_button.is_none() && is_pen(), cx);
        if self.pointer.resize.is_some() {
            return match event.pressed_button {
                Some(_) => self.resize_column(event.position.x, cx),
                None => self.pointer.resize = None,
            };
        }
        self.inner_drag_moved(event, window, cx);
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
            (true, MouseButton::Left) if self.rows.archive.is_none() => self.drag_out(window, cx),
            (true, button) => self.start_inner_drag(button, cx),
            (false, MouseButton::Left) => self.start_box(&press, event.position, window, cx),
            (false, _) => {}
        }
    }

    fn mouse_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.pointer.resize = None;
        if self.pointer.boxed.is_some() {
            return self.end_box(cx);
        }
        if self.inner_dropped(event, window, cx) {
            return;
        }
        let Some(press) = self.pointer.press.take().filter(|press| press.button == event.button) else { return };
        if let Some((row, keys)) = press.then_click {
            self.click(row, keys);
            self.selection_changed(cx);
        }
        if press.then_open {
            self.ask(Command::Action(ActionId::Open), window, cx);
        }
        if press.button == MouseButton::Right {
            self.ask(Command::ShowMenu(event.position), window, cx);
        }
    }
}
