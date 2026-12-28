//! Whether fingers are used now. Then everything to press is large enough for one.
//!
//! Only the thread of the window draws and hears the user, so this is kept there.

use std::cell::Cell;

use gpui::{
    AnyElement, App, Div, HitboxBehavior, InteractiveElement, IntoElement, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, PlatformInput, Point, ScrollEvent, ScrollSource, SharedString,
    Stateful, StatefulInteractiveElement, Styled, TouchDragEvent, TouchPhase, Window, canvas, div, px,
};

/// What a finger can hit without looking twice, in pixels.
pub const TARGET: f32 = 44.;
/// Two fingers twice as far apart are this many pixels of scrolling.
const PER_DOUBLE: f32 = 100.;

thread_local! {
    static IS_ON: Cell<bool> = const { Cell::new(false) };
    static SELECTS_SEVERAL: Cell<bool> = const { Cell::new(false) };
}

pub fn is_on() -> bool {
    IS_ON.get()
}

/// The sizes only follow after `app::apply_look`.
pub fn set(is_on: bool) {
    IS_ON.set(is_on);
    SELECTS_SEVERAL.set(false);
}

/// How large something to press is that has the size `usual` for a mouse.
pub fn target(usual: f32) -> f32 {
    if is_on() { usual.max(TARGET) } else { usual }
}

/// Whether each tap adds an item to the selection or takes it out.
pub fn selects_several() -> bool {
    SELECTS_SEVERAL.get()
}

pub fn select_several(is_on: bool) {
    SELECTS_SEVERAL.set(is_on);
}

/// The scrolling that says how much farther apart two fingers are now. It zooms, as Ctrl and the wheel do.
pub fn zoom_to_scroll(times: f32) -> f32 {
    times.max(0.01).log2() * PER_DOUBLE
}

/// How many times larger a scroll makes things. One notch of a wheel makes them `notch` times larger.
pub fn zoom_of(event: &ScrollEvent, notch: f32) -> f32 {
    const LINE: Pixels = px(20.);
    let turned = f32::from(event.delta.pixel_delta(LINE).y);
    match event.source {
        ScrollSource::Touch => (turned / PER_DOUBLE).exp2(),
        // A notch is three lines.
        ScrollSource::Pointer => notch.powf(turned / f32::from(LINE * 3.)),
    }
}

/// Something small that keeps its looks. A finger may also press beside it.
pub fn roomy(
    id: SharedString,
    small: impl IntoElement,
    press: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let room = div().id(id).flex().flex_none().items_center().child(small);
    if is_on() { room.h(px(TARGET)).on_click(move |_, window, cx| press(window, cx)) } else { room }
}

/// Lets a finger drag this, as the mouse does with the left button. Elsewhere a finger that moves scrolls.
pub fn draggable(element: impl IntoElement) -> AnyElement {
    let listen = canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        |_, hitbox, window, _| {
            window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                if !phase.bubble() || !hitbox.is_hovered(window) {
                    return;
                }
                if event.phase == TouchPhase::Started {
                    if window.default_prevented() {
                        return;
                    }
                    window.prevent_default();
                }
                mouse(MouseButton::Left, event.phase, event.position, window, cx);
            });
        },
    );
    div().relative().size_full().child(element).child(listen.absolute().inset_0()).into_any_element()
}

/// Does what a mouse would do with this button held. After this event, because listeners do not hear another one
/// while they are busy with the first.
pub fn mouse(button: MouseButton, phase: TouchPhase, at: Point<Pixels>, window: &Window, cx: &mut App) {
    let modifiers = Modifiers::default();
    let event = match phase {
        TouchPhase::Started => PlatformInput::MouseDown(MouseDownEvent {
            button,
            position: at,
            modifiers,
            click_count: 1,
            first_mouse: false,
        }),
        TouchPhase::Moved => {
            PlatformInput::MouseMove(MouseMoveEvent { position: at, pressed_button: Some(button), modifiers })
        }
        TouchPhase::Ended => PlatformInput::MouseUp(MouseUpEvent { button, position: at, modifiers, click_count: 1 }),
        // As when the button was let go outside: whoever follows the mouse gives up.
        TouchPhase::Cancelled => {
            PlatformInput::MouseMove(MouseMoveEvent { position: at, pressed_button: None, modifiers })
        }
    };
    window.defer(cx, move |window, cx| _ = window.dispatch_event(event, cx));
}

#[cfg(test)]
#[path = "../../tests/unit/ui/touch.rs"]
mod tests;
