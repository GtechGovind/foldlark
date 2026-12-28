//! The small movements of the app. They never hold back a click or a key.
//!
//! With motion off, GPUI draws the end at once and asks for no extra frames.

use std::time::{Duration, Instant};

use backend_core::settings::Settings;
use gpui::{Animation, AnimationExt, AnyElement, App, ElementId, Global, IntoElement, Styled, Window, px};
use gpui_component::theme::Theme;

use super::{icons::icon, theme::colors};

/// No movement takes longer at the usual speed.
pub const LONGEST: Duration = Duration::from_millis(160);
/// For something that opens above the rest, such as the preview.
const OPEN: Duration = LONGEST;
/// For what replaces something else, such as another folder. It starts half visible, so nothing flashes.
const CHANGE: Duration = Duration::from_millis(120);
/// For sheets that slide apart.
const SLIDE: Duration = LONGEST;
/// How far a sheet travels when the movement is at its most.
const FARTHEST: f32 = 28.;

/// What the user chose. Without it, as for a new user.
struct Chosen {
    /// 1 is the usual speed, 2 is twice as fast.
    speed: f32,
    movement: f32,
}

impl Global for Chosen {}

pub fn set(settings: &Settings, cx: &mut App) {
    cx.set_global(Chosen {
        speed: f32::from(settings.motion_speed.clamp(50, 200)) / 100.,
        movement: f32::from(settings.movement.min(100)) / 100.,
    });
    let longest = time(LONGEST, cx);
    // Dialogs of the component library take this one.
    Theme::global_mut(cx).motion.duration_normal = longest;
}

/// How long `usual` takes at the chosen speed.
fn time(usual: Duration, cx: &App) -> Duration {
    usual.min(LONGEST).div_f32(cx.try_global::<Chosen>().map_or(1., |chosen| chosen.speed))
}

fn distance(cx: &App) -> f32 {
    FARTHEST * cx.try_global::<Chosen>().map_or(0.5, |chosen| chosen.movement)
}

/// Fades in and rises a little when it first appears.
pub fn appear<E: IntoElement + Styled + 'static>(element: E, id: impl Into<ElementId>, cx: &App) -> impl IntoElement {
    let distance = distance(cx);
    element
        .with_animation(id, once(OPEN, cx), move |element, done| element.opacity(done).top(px(distance * (1. - done))))
}

/// Comes in again each time `id` changes: a deeper folder from below, one above from the top.
pub fn replace<E: IntoElement + Styled + 'static>(
    element: E,
    id: impl Into<ElementId>,
    is_deeper: bool,
    cx: &App,
) -> impl IntoElement {
    let distance = if is_deeper { distance(cx) } else { -distance(cx) };
    element.with_animation(id, once(CHANGE, cx), move |element, done| {
        element.opacity(0.5 + done / 2.).top(px(distance * (1. - done)))
    })
}

/// A number on its way to another one, for what the fingers can take over at any time.
#[derive(Default)]
pub struct Slide {
    from: f32,
    to: f32,
    started: Option<Instant>,
}

impl Slide {
    /// Moves there by itself.
    pub fn go(&mut self, to: f32, cx: &App) {
        if self.to != to {
            *self = Self { from: self.at(cx), to, started: Some(cx.background_executor().now()) };
        }
    }

    /// Is there at once, as when it follows the fingers.
    pub fn set(&mut self, to: f32) {
        *self = Self { from: to, to, started: None };
    }

    /// Where it ends.
    pub fn end(&self) -> f32 {
        self.to
    }

    pub fn at(&self, cx: &App) -> f32 {
        let Some(started) = self.started.filter(|_| !cx.reduce_motion()) else { return self.to };
        let passed = cx.background_executor().now().saturating_duration_since(started);
        let done = passed.as_secs_f32() / time(SLIDE, cx).as_secs_f32();
        if done >= 1. { self.to } else { self.from + (self.to - self.from) * slower_at_the_end(done) }
    }

    /// Where it is in this frame. While it moves, it asks for the next one.
    pub fn draw(&mut self, window: &Window, cx: &App) -> f32 {
        let at = self.at(cx);
        if at == self.to {
            self.started = None;
        } else {
            window.request_animation_frame();
        }
        at
    }
}

/// Says that something is being loaded. Show it only while that is so, because it draws every frame.
pub fn spinner(size: f32, cx: &App) -> AnyElement {
    let turn = Animation::new(Duration::from_millis(800)).repeat();
    icon("loader-circle", px(size))
        .text_color(colors(cx).accent_text)
        .with_animation("spinner", turn, |icon, done| {
            icon.with_transformation(gpui::Transformation::rotate(gpui::percentage(done)))
        })
        .into_any_element()
}

/// A placeholder that breathes until the real thing is here.
pub fn waiting<E: IntoElement + Styled + 'static>(element: E, id: impl Into<ElementId>) -> impl IntoElement {
    let breath = Animation::new(Duration::from_millis(1400)).repeat();
    element
        .with_animation(id, breath, |element, done| element.opacity(0.7 + 0.3 * (done * std::f32::consts::TAU).cos()))
}

/// A movement of our own kind, for what the ones above do not fit.
pub fn once(usual: Duration, cx: &App) -> Animation {
    Animation::new(time(usual, cx)).with_easing(slower_at_the_end)
}

/// Quick at first and slow at the end.
fn slower_at_the_end(done: f32) -> f32 {
    1. - (1. - done).powi(3)
}

#[cfg(test)]
#[path = "../../tests/unit/ui/motion.rs"]
mod tests;
