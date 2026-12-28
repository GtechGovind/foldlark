//! Fingers in the window, and the mode with large targets, which comes with them and goes with the mouse.

use std::time::Duration;

use backend_core::{
    logs::{Job, events},
    settings::Touch,
};
use backend_engine::touch::{Finger, Fingers as Heard};
use gpui::{
    App, Context, Entity, LongPressEvent, MouseButton, MouseMoveEvent, Pixels, Point, Task, TouchPhase, Window, point,
    px,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::{MainWindow, fingers::Fingers};
use crate::{
    app::{self, Backend},
    ui::touch,
};

/// The targets grow only when the fingers have rested, or the second tap of two would hit something else.
const CALM: Duration = Duration::from_millis(700);
/// A hand on the desk moves the mouse a little.
const MOUSE_USED: f32 = 6.;
/// A finger that is held may shake.
const HELD: f32 = 10.;

#[derive(Default)]
pub struct Touching {
    fingers: Fingers,
    calm: Option<Task<()>>,
    /// Where the mouse was when it was first heard of in touch mode.
    mouse: Option<Point<Pixels>>,
    /// A long press works like the right button.
    held: Option<Held>,
}

struct Held {
    from: Point<Pixels>,
    is_moved: bool,
}

/// `None` in a test, whose windows are not real ones.
fn handle_of(window: &Window) -> Option<isize> {
    if cfg!(test) {
        return None;
    }
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
}

/// Hears the fingers in this window until it closes.
pub(super) fn follow(window: &Window, cx: &mut Context<MainWindow>) -> Task<()> {
    let Some(handle) = handle_of(window) else { return Task::ready(()) };
    let Ok(heard) = Heard::of(handle) else {
        // Windows makes a mouse of the fingers then, so everything can still be reached.
        Job::start(events::TOUCH_MODE).failed("not_heard");
        return Task::ready(());
    };
    cx.spawn_in(window, async move |this, cx| {
        while let Some(finger) = heard.next().await {
            let told = cx.update(|window, cx| {
                if let Some(this) = this.upgrade() {
                    MainWindow::touched(&this, finger, window, cx);
                }
            });
            if told.is_err() {
                break;
            }
        }
    })
}

impl MainWindow {
    pub(super) fn touched(view: &Entity<Self>, finger: Finger, window: &mut Window, cx: &mut App) {
        let (x, y) = finger.at;
        let at = point(px(x as f32), px(y as f32)) / window.scale_factor();
        let input = view.update(cx, |this, cx| {
            let input = this.touch.fingers.hear(finger.id, finger.does, at);
            this.touch.calm = this.touch.fingers.is_empty().then(|| {
                cx.spawn(async move |_, cx| {
                    cx.background_executor().timer(CALM).await;
                    cx.update(|cx| {
                        if is_automatic(cx) {
                            app::set_touch_mode(true, cx);
                        }
                    });
                })
            });
            input
        });
        // Not while this view is busy, because it listens too.
        if let Some(input) = input {
            window.dispatch_event(input, cx);
        }
    }

    /// Registered before all others, so it hears of a long press only when nobody else wanted it.
    pub(super) fn watch_touch(view: Entity<Self>, window: &mut Window) {
        let pressed = view.clone();
        window.on_mouse_event(move |event: &LongPressEvent, phase, window, cx| {
            if phase.bubble() {
                pressed.update(cx, |this, cx| this.long_pressed(event, window, cx));
            }
        });
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
            if phase.capture() && touch::is_on() {
                view.update(cx, |this, cx| this.mouse_moved(event, cx));
            }
        });
    }

    /// Holding is the right button: lifting the finger opens the menu, and moving it drags what is under it.
    fn long_pressed(&mut self, event: &LongPressEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.phase {
            TouchPhase::Started => {
                if window.default_prevented() {
                    return;
                }
                window.prevent_default();
                self.touch.held = Some(Held { from: event.start_position, is_moved: false });
            }
            TouchPhase::Moved => {
                let Some(held) = &mut self.touch.held else { return };
                let moved = event.position - held.from;
                held.is_moved |= f32::from(moved.x).hypot(f32::from(moved.y)) >= HELD;
                if !held.is_moved {
                    return;
                }
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                if self.touch.held.take().is_none() {
                    return;
                }
            }
        }
        touch::mouse(MouseButton::Right, event.phase, event.position, window, cx);
    }

    /// Whoever takes the mouse again gets everything as it was.
    fn mouse_moved(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        // These moves are our own, for a finger that drags.
        if !self.touch.fingers.is_empty() || event.pressed_button.is_some() || !is_automatic(cx) {
            return;
        }
        let moved = event.position - *self.touch.mouse.get_or_insert(event.position);
        if f32::from(moved.x).hypot(f32::from(moved.y)) >= MOUSE_USED {
            (self.touch.mouse, self.touch.calm) = (None, None);
            app::set_touch_mode(false, cx);
        }
    }
}

fn is_automatic(cx: &App) -> bool {
    Backend::engine(cx).settings.read(|settings| settings.touch) == Touch::Automatic
}

#[cfg(test)]
#[path = "../../tests/unit/window/touch.rs"]
mod tests;
