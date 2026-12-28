//! Scrolling that moves the sheets: a wheel or two fingers open the stack, and two fingers
//! sideways go back and forward with the sheet under them.

use backend_core::actions::ActionId;
use gpui::{
    App, Context, Entity, MouseButton, MouseDownEvent, NavigationDirection, Pixels, Point, ScrollDelta, ScrollEvent,
    ScrollSource, TouchPhase, Window, point,
};
use gpui_component::WindowExt;

use super::{MainWindow, going::Step, stack::Layout};
use crate::app::Backend;

/// Fingers never move quite straight, so this much decides which way they go.
const DECIDES: f32 = 8.;
/// Two fingers down this far open the stack fully.
const TRAVEL: f32 = 260.;
/// Where nothing lies behind, the sheet gives way only this much.
const GIVES: f32 = 36.;

/// What the fingers on the touchpad move, from the first touch until they and their momentum are gone.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Gesture {
    #[default]
    Undecided,
    /// Whatever is under the pointer scrolls.
    Content,
    Fan,
    Sheet,
    /// They have gone back or forward. The rest of the movement does nothing.
    Done,
}

impl MainWindow {
    pub(super) fn watch(view: Entity<Self>, window: &mut Window) {
        Self::watch_touch(view.clone(), window);
        Self::watch_mouse(view, window);
    }

    /// Looks at each scroll, and at the side buttons of the mouse, before anything under the pointer does.
    fn watch_mouse(view: Entity<Self>, window: &mut Window) {
        let pressed = view.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window: &mut Window, cx: &mut App| {
            if !phase.capture() {
                return;
            }
            pressed.update(cx, |this, cx| {
                this.dragged = None;
                let action = match event.button {
                    MouseButton::Navigate(NavigationDirection::Back) => ActionId::GoBack,
                    MouseButton::Navigate(NavigationDirection::Forward) => ActionId::GoForward,
                    _ => return,
                };
                let is_on = Backend::engine(cx).settings.read(|settings| settings.side_buttons);
                if is_on && !this.is_covered(window, cx) {
                    this.run_action(action, window, cx);
                    // What lay under the pointer is leaving, so it must not take the keyboard.
                    cx.stop_propagation();
                }
            });
        });
        window.on_mouse_event(move |event: &ScrollEvent, phase, window: &mut Window, cx: &mut App| {
            if phase.capture() && view.update(cx, |this, cx| this.scrolled(event, window, cx)) {
                cx.stop_propagation();
            }
        });
    }

    /// Whether something lies above the sheets and wants an answer or a look first.
    fn is_covered(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        window.has_active_dialog(cx) || self.preview.read(cx).is_open() || self.palette.read(cx).is_open()
    }

    /// Whether the scroll was meant for the sheets.
    fn scrolled(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.is_covered(window, cx) {
            return false;
        }
        match event.delta {
            // Control changes the size of the icons.
            _ if event.modifiers.control => false,
            ScrollDelta::Lines(lines) => self.wheel_turned(lines.y, event, window, cx),
            ScrollDelta::Pixels(moved) => self.fingers_moved(moved, event, window, cx),
        }
    }

    /// Whether a scroll here, or with Alt anywhere, is about the sheets behind.
    fn is_for_fan(&self, up: bool, event: &ScrollEvent, window: &Window, cx: &App) -> bool {
        let layout = Layout::of(window, cx);
        if self.lines_behind(layout.is_small).is_empty()
            || !Backend::engine(cx).settings.read(|settings| settings.stack_scroll)
        {
            return false;
        }
        let is_over = layout.sheets.contains(&event.position);
        event.modifiers.alt || is_over && self.is_over_sheet_behind(event.position.y, up, &layout, cx)
    }

    fn wheel_turned(&mut self, lines: f32, event: &ScrollEvent, window: &Window, cx: &mut Context<Self>) -> bool {
        let up = lines > 0.;
        if lines == 0. || !self.is_for_fan(up, event, window, cx) {
            return false;
        }
        if up {
            self.open_fan(cx)
        } else {
            self.close_fan(cx)
        }
        true
    }

    fn fingers_moved(
        &mut self,
        moved: Point<Pixels>,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if event.touch_phase == TouchPhase::Started {
            (self.gesture, self.fingers) = (Gesture::Undecided, Point::default());
        }
        if matches!(event.touch_phase, TouchPhase::Ended | TouchPhase::Cancelled) {
            let is_for_sheets = self.fingers_gone(cx);
            // What a finger sets in motion glides on. The sheets do not.
            if is_for_sheets && event.source == ScrollSource::Touch {
                self.gesture = Gesture::Done;
            }
            return is_for_sheets;
        }
        self.fingers += point(f32::from(moved.x), f32::from(moved.y));
        let Point { x, y } = self.fingers;
        if self.gesture == Gesture::Undecided && x.abs().max(y.abs()) >= DECIDES {
            let swipes = Backend::engine(cx).settings.read(|settings| settings.swipe);
            // A list of names goes sideways itself, as long as there is more.
            let list = self.active_pane().and_then(|pane| pane.shown_folder());
            let swipes = swipes && !list.is_some_and(|list| list.read(cx).can_scroll_sideways(x));
            self.gesture =
                if x.abs() > 1.5 * y.abs() && swipes && Layout::of(window, cx).sheets.contains(&event.position) {
                    Gesture::Sheet
                } else if self.is_for_fan(y > 0., event, window, cx) {
                    self.load_fan(cx);
                    Gesture::Fan
                } else {
                    Gesture::Content
                };
        }
        match self.gesture {
            Gesture::Undecided | Gesture::Content => return false,
            Gesture::Fan => {
                let open = self.fan.open.at(cx) + f32::from(moved.y) / TRAVEL;
                self.fan.open.set(open.clamp(0., 1.));
            }
            Gesture::Sheet => self.swipe(x, window, cx),
            Gesture::Done => {}
        }
        cx.notify();
        true
    }

    /// The sheet follows the fingers, and far enough it goes.
    fn swipe(&mut self, x: f32, window: &mut Window, cx: &mut Context<Self>) {
        let can_go = self.active_panes().is_some_and(|panes| panes.active().beside(x < 0.).is_some());
        let distance = Backend::engine(cx).settings.read(|settings| f32::from(settings.swipe_distance.clamp(40, 400)));
        if !can_go {
            self.swiped.set(GIVES * (x / 200.).tanh());
        } else if x.abs() < distance {
            self.swiped.set(x);
        } else {
            self.gesture = Gesture::Done;
            self.swiped.set(0.);
            self.go_to(if x > 0. { Step::Back } else { Step::Forward }, window, cx);
        }
    }

    fn fingers_gone(&mut self, cx: &mut Context<Self>) -> bool {
        let gesture = std::mem::take(&mut self.gesture);
        match gesture {
            Gesture::Undecided | Gesture::Content => return false,
            // On to the side it was moved to.
            Gesture::Fan if self.fingers.y > 0. && self.fan.open.end() > 0.2 => self.open_fan(cx),
            Gesture::Fan => self.close_fan(cx),
            Gesture::Sheet => self.swiped.go(0., cx),
            Gesture::Done => {}
        }
        cx.notify();
        true
    }
}

#[cfg(test)]
#[path = "../../tests/unit/window/gestures.rs"]
mod tests;
