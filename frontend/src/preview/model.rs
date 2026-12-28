//! A model that turns with the mouse.

use std::{f32::consts::FRAC_PI_2, sync::Arc, time::Instant};

use backend_engine::media::{FIRST_VIEW, Model, View};
use gpui::{
    Context, CursorStyle, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, RenderImage, Role,
    ScrollEvent, Subscription, Task, Window, canvas, div, img, prelude::*,
};

use super::{
    panel::{self, Kind},
    pixels::to_image,
    tools::Zoom,
};
use crate::{
    app::Backend,
    ui::{
        text::t,
        touch::{draggable, zoom_of},
    },
};

/// How far a pixel of the mouse and a key turn the model.
const PER_PIXEL: f32 = 0.01;
const PER_KEY: f32 = 0.15;
const ZOOM_STEP: f32 = 1.25;
const ZOOMS: std::ops::RangeInclusive<f32> = 0.25..=16.;
/// Drawing that takes longer is coarser while the model turns, so that it follows the mouse.
const FAST: f32 = 0.04;
/// The most points of a drawing, and the least part of it that is drawn while turning.
const MOST_POINTS: f32 = 8e6;
const COARSEST: f32 = 0.25;

pub struct ModelView {
    model: Model,
    view: View,
    image: Option<Arc<RenderImage>>,
    /// What `image` shows, and in which size.
    shown: Option<(View, (u32, u32))>,
    drawing: Option<Task<()>>,
    /// Seconds that one drawing with all its points takes.
    cost: f32,
    dragged_from: Option<Point<Pixels>>,
    problem: Option<&'static str>,
    _released: Subscription,
}

impl ModelView {
    pub fn new(model: Model, cx: &mut Context<Self>) -> Self {
        // GPUI keeps drawn pictures in graphics memory until it is told.
        let released = cx.on_release(|this, cx| {
            if let Some(image) = this.image.take() {
                cx.drop_image(image, None);
            }
        });
        Self {
            model,
            view: FIRST_VIEW,
            image: None,
            shown: None,
            drawing: None,
            cost: 0.,
            dragged_from: None,
            problem: None,
            _released: released,
        }
    }

    pub fn triangles(&self) -> u64 {
        self.model.triangles
    }

    /// Why it can no longer be drawn.
    pub fn problem(&self) -> Option<&'static str> {
        self.problem
    }

    fn zoom_by(&mut self, factor: f32, cx: &mut Context<Self>) {
        self.view.zoom = (self.view.zoom * factor).clamp(*ZOOMS.start(), *ZOOMS.end());
        cx.notify();
    }

    fn turn(&mut self, around: f32, above: f32, cx: &mut Context<Self>) {
        self.view.around = (self.view.around + around) % std::f32::consts::TAU;
        // Not over the top, where left and right would change places.
        self.view.above = (self.view.above + above).clamp(-FRAC_PI_2, FRAC_PI_2);
        cx.notify();
    }

    /// Returns whether the key did something here.
    pub fn key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match key {
            "+" | "=" => self.zoom_in(window, cx),
            "-" => self.zoom_out(window, cx),
            "0" => self.fit(window, cx),
            "up" => self.turn(0., PER_KEY, cx),
            "down" => self.turn(0., -PER_KEY, cx),
            // With Shift. Alone they go to another file.
            "left" => self.turn(PER_KEY, 0., cx),
            "right" => self.turn(-PER_KEY, 0., cx),
            _ => return false,
        }
        true
    }

    /// Draws again when the image shows something else. One drawing at a time, always the newest.
    fn draw(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.drawing.is_some() || self.problem.is_some() {
            return;
        }
        let body = panel::body(Kind::Wide, window).size;
        let [width, height] = [body.width, body.height].map(|side| f32::from(side) * window.scale_factor());
        let fits = (MOST_POINTS / (width * height)).sqrt().min(1.);
        let size = |part: f32| ((width * part).max(1.) as u32, (height * part).max(1.) as u32);
        // At first nobody knows how long it takes, so there is a coarse one to look at soon.
        let moves = self.shown.is_none_or(|(view, _)| view != self.view);
        let part = match (moves, self.shown.is_none()) {
            (_, true) => 0.5,
            (true, _) if self.cost > FAST => (FAST / self.cost).sqrt().max(COARSEST),
            _ => 1.,
        };
        let wanted = (self.view, size(fits * part));
        if self.shown == Some(wanted) {
            return;
        }
        let started = Instant::now();
        let drawing = Backend::engine(cx).media.model(&self.model, wanted.0, wanted.1);
        self.drawing = Some(cx.spawn_in(window, async move |this, cx| {
            let picture = match &drawing {
                Ok(drawing) => drawing.next().await.unwrap_or(Err("read_failed")),
                Err(_) => Err("no_thread"),
            };
            // An error means that the preview has closed.
            let _ = this.update_in(cx, |this, window, cx| {
                this.drawing = None;
                match picture {
                    Ok(picture) => {
                        this.shown = Some(wanted);
                        this.cost = started.elapsed().as_secs_f32() / (part * part);
                        if let Some(old) = std::mem::replace(&mut this.image, to_image(picture)) {
                            cx.drop_image(old, Some(window));
                        }
                    }
                    Err(code) => this.problem = Some(code),
                }
                cx.notify();
            });
        }));
    }

    fn drag(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(from) = self.dragged_from else { return };
        // The button may have been let go outside the window.
        if event.pressed_button != Some(MouseButton::Left) {
            self.dragged_from = None;
            return;
        }
        self.dragged_from = Some(event.position);
        let by = event.position - from;
        self.turn(-f32::from(by.x) * PER_PIXEL, f32::from(by.y) * PER_PIXEL, cx);
    }

    fn wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.zoom_by(zoom_of(event, ZOOM_STEP), cx);
        cx.stop_propagation();
    }
}

impl Zoom for ModelView {
    fn percent(&self) -> u32 {
        (self.view.zoom * 100.).round() as u32
    }

    fn zoom_in(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.zoom_by(ZOOM_STEP, cx);
    }

    fn zoom_out(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.zoom_by(1. / ZOOM_STEP, cx);
    }

    /// The whole model, seen as at first.
    fn fit(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.view = FIRST_VIEW;
        cx.notify();
    }
}

impl Render for ModelView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.draw(window, cx);
        let (moved, ended) = (cx.weak_entity(), cx.weak_entity());
        let listen = canvas(
            |_, _, _| (),
            // Also outside the panel, as long as the button is held.
            move |_, (), window, _| {
                window.on_mouse_event(move |event: &MouseMoveEvent, _, _, cx| {
                    // The preview may be closed by now.
                    let _ = moved.update(cx, |this, cx| this.drag(event, cx));
                });
                window.on_mouse_event(move |_: &MouseUpEvent, _, _, cx| {
                    let _ = ended.update(cx, |this, _| this.dragged_from = None);
                });
            },
        );
        draggable(
            div()
                .id("preview-model")
                .debug_selector(|| "preview-model".into())
                .role(Role::Image)
                .aria_label(t("preview.model"))
                .relative()
                .size_full()
                .overflow_hidden()
                .cursor(CursorStyle::OpenHand)
                .on_scroll(cx.listener(Self::wheel))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, _, _| this.dragged_from = Some(event.position)),
                )
                .when(self.dragged_from.is_some(), |model| model.child(listen))
                .children(self.image.clone().map(|image| img(image).absolute().inset_0().size_full())),
        )
    }
}

#[cfg(test)]
#[path = "../../tests/unit/preview/model.rs"]
pub mod tests;
