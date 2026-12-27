//! The few small movements of the app. They never hold back a click or a key.
//!
//! With motion off, GPUI draws the end at once and asks for no extra frames.

use std::time::Duration;

use gpui::{Animation, AnimationExt, ElementId, IntoElement, Styled};

/// For something that opens above the rest, such as the preview.
const OPEN: Duration = Duration::from_millis(120);
/// For what replaces something else, such as another folder. It starts half visible, so nothing flashes.
const CHANGE: Duration = Duration::from_millis(90);

/// Fades in when it first appears.
pub fn appear<E: IntoElement + Styled + 'static>(element: E, id: impl Into<ElementId>) -> impl IntoElement {
    element
        .with_animation(id, Animation::new(OPEN).with_easing(slower_at_the_end), |element, done| element.opacity(done))
}

/// Fades in again each time `id` changes.
pub fn replace<E: IntoElement + Styled + 'static>(element: E, id: impl Into<ElementId>) -> impl IntoElement {
    element.with_animation(id, Animation::new(CHANGE).with_easing(slower_at_the_end), |element, done| {
        element.opacity(0.5 + done / 2.)
    })
}

fn slower_at_the_end(done: f32) -> f32 {
    1. - (1. - done).powi(3)
}
