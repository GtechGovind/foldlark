//! One picture that can be zoomed, moved and rotated.

use std::sync::Arc;

use backend_core::{
    items::ItemPath,
    logs::{Job, events::PREVIEW_OPEN},
};
use backend_engine::media::Picture;
use gpui::{
    Context, IntoElement, MouseButton, MouseMoveEvent, PinchEvent, Pixels, Point, Render, RenderImage, Role,
    ScrollEvent, Size, Subscription, Task, Window, div, img, point, prelude::*, px, size,
};

use super::{
    panel::{self, Kind},
    pixels::{draw, to_image, turned},
    tools::Zoom,
};
use crate::{
    app::{Backend, Command, Run},
    ui::{
        text::t,
        touch::{draggable, zoom_of},
    },
};

/// The most pixels asked for, on the longest side.
const MOST: u32 = 8192;
const MOST_OF_DRAWING: u32 = 4096;
const MAX_ZOOM: f32 = 32.;
const CORNERS: f32 = 14.;
const ZOOM_STEP: f32 = 1.25;
/// How far a key moves the picture.
const MOVE_STEP: Pixels = px(60.);

pub struct PictureView {
    path: ItemPath,
    run: Run,
    image: Option<Arc<RenderImage>>,
    /// Quarter turns to the right: of `image`, and as the user wants it.
    image_turns: u8,
    turns: u8,
    /// Small copies and drawings fill the panel. A picture with all its pixels is never made larger.
    fills: bool,
    drawing: Option<Arc<[u8]>>,
    /// Pixels asked for. An image that has as many may have more in its file.
    edge: u32,
    /// 1 shows the whole picture.
    zoom: f32,
    /// How far its middle is from the middle of the panel.
    moved: Point<Pixels>,
    dragged_from: Option<Point<Pixels>>,
    turning: Option<Task<()>>,
    more_pixels: Option<Task<()>>,
    _released: Subscription,
}

/// The pixels that fill the panel on this screen.
pub fn edge(body: Size<Pixels>, window: &Window) -> u32 {
    ((f32::from(body.width.max(body.height)) * window.scale_factor()).ceil() as u32).clamp(1, MOST)
}

impl PictureView {
    pub fn new(path: ItemPath, edge: u32, run: Run, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        // GPUI keeps drawn pictures in graphics memory until it is told.
        let released = cx.on_release(|this, cx| {
            if let Some(image) = this.image.take() {
                cx.drop_image(image, None);
            }
        });
        Self {
            path,
            run,
            image: None,
            image_turns: 0,
            turns: 0,
            fills: true,
            drawing: None,
            edge,
            zoom: 1.,
            moved: Point::default(),
            dragged_from: None,
            turning: None,
            more_pixels: None,
            _released: released,
        }
    }

    pub fn set_small(&mut self, picture: Picture, cx: &mut Context<Self>) {
        self.set_picture(picture, true, cx);
    }

    pub fn set_sharp(&mut self, picture: Picture, cx: &mut Context<Self>) {
        self.set_picture(picture, false, cx);
    }

    /// What another program drew. It has no more pixels than these.
    pub fn set_page(&mut self, picture: Picture, cx: &mut Context<Self>) {
        self.more_pixels = Some(Task::ready(()));
        self.set_picture(picture, true, cx);
    }

    pub fn set_drawing(&mut self, svg: Arc<[u8]>, image: Arc<RenderImage>, cx: &mut Context<Self>) {
        self.drawing = Some(svg);
        self.turn(image, 0, true, cx);
    }

    fn set_picture(&mut self, picture: Picture, fills: bool, cx: &mut Context<Self>) {
        if let Some(image) = to_image(picture) {
            self.turn(image, 0, fills, cx);
        }
    }

    /// Shows `image` once it is turned the way the user wants. It has had `image_turns` so far.
    fn turn(&mut self, image: Arc<RenderImage>, image_turns: u8, fills: bool, cx: &mut Context<Self>) {
        let turns = (self.turns + 4 - image_turns) % 4;
        if turns == 0 {
            if let Some(old) = self.image.replace(image) {
                cx.drop_image(old, None);
            }
            (self.image_turns, self.fills, self.turning) = (image_turns, fills, None);
            cx.notify();
            return;
        }
        // GPUI cannot draw a picture at an angle, so its pixels are turned.
        let turned = cx.background_spawn(async move { turned(&image, turns) });
        self.turning = Some(cx.spawn(async move |this, cx| {
            let Some(image) = turned.await else { return };
            // An error means that the preview has closed.
            let _ = this.update(cx, |this, cx| this.turn(image, (image_turns + turns) % 4, fills, cx));
        }));
    }

    pub fn rotate(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.turns = (self.turns + 1) % 4;
        self.moved = Point::default();
        // A turn that is still running looks again when it is done.
        if self.turning.is_none()
            && let Some(image) = self.image.clone()
        {
            self.turn(image, self.image_turns, self.fills, cx);
        }
    }

    /// Returns whether the key did something here.
    pub fn key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let step = MOVE_STEP;
        match key {
            "+" | "=" => self.zoom_in(window, cx),
            "-" => self.zoom_out(window, cx),
            "0" => self.fit(window, cx),
            "r" => self.rotate(window, cx),
            "up" => self.move_by(point(px(0.), step), window, cx),
            "down" => self.move_by(point(px(0.), -step), window, cx),
            // With Shift. Alone they go to another file.
            "left" => self.move_by(point(step, px(0.)), window, cx),
            "right" => self.move_by(point(-step, px(0.)), window, cx),
            _ => return false,
        }
        true
    }

    /// Zooms so that what is at `at`, measured from the middle of the panel, stays there.
    fn zoom_by(&mut self, factor: f32, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let old = self.zoom;
        self.zoom = (old * factor).clamp(1., MAX_ZOOM);
        let grown = self.zoom / old;
        self.moved = at - (at - self.moved) * grown;
        self.keep_inside(window);
        cx.notify();
    }

    fn move_by(&mut self, by: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.moved += by;
        self.keep_inside(window);
        cx.notify();
    }

    /// The picture never leaves the panel: its edge stops at the panel's edge.
    fn keep_inside(&mut self, window: &Window) {
        let (body, shown) = (panel::body(Kind::Picture, window).size, self.size(window));
        let stop = |moved: Pixels, shown: Pixels, body: Pixels| {
            let most = ((shown - body) / 2.).max(px(0.));
            moved.clamp(-most, most)
        };
        self.moved = point(stop(self.moved.x, shown.width, body.width), stop(self.moved.y, shown.height, body.height));
    }

    /// Pixels of the image on its longest side.
    fn longest(&self) -> u32 {
        self.image.as_ref().map_or(0, |image| i32::from(image.size(0).width.max(image.size(0).height)) as u32)
    }

    /// The size on screen now.
    pub(super) fn size(&self, window: &Window) -> Size<Pixels> {
        let Some(image) = &self.image else { return Size::default() };
        let (body, pixels) = (panel::body(Kind::Picture, window).size, image.size(0));
        let (width, height) = (i32::from(pixels.width).max(1) as f32, i32::from(pixels.height).max(1) as f32);
        let mut scale = (f32::from(body.width) / width).min(f32::from(body.height) / height);
        if !self.fills && self.longest() < self.edge {
            scale = scale.min(1. / window.scale_factor());
        }
        size(px(width * scale * self.zoom), px(height * scale * self.zoom))
    }

    /// Loads the picture again with all its pixels, once, when it would be blurry.
    fn get_more_pixels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let has = self.longest();
        let shown = self.size(window);
        let needs = f32::from(shown.width.max(shown.height)) * window.scale_factor();
        let is_small_copy = self.fills && self.drawing.is_none();
        if self.more_pixels.is_some() || is_small_copy || has < self.edge || needs <= has as f32 {
            return;
        }
        if let Some(svg) = self.drawing.clone() {
            let drawn = draw(svg, MOST_OF_DRAWING, cx);
            self.more_pixels = Some(cx.spawn(async move |this, cx| {
                let Some(image) = drawn.await else { return };
                let _ = this.update(cx, |this, cx| this.turn(image, 0, true, cx));
            }));
            return;
        }
        let loading = Backend::engine(cx).media.picture(self.path.clone(), MOST);
        self.more_pixels = Some(cx.spawn_in(window, async move |this, cx| {
            let picture = match &loading {
                Ok(loading) => loading.next().await.unwrap_or(Err("read_failed")),
                Err(_) => Err("no_thread"),
            };
            let _ = this.update_in(cx, |this, window, cx| match picture {
                Ok(picture) => {
                    this.edge = MOST;
                    this.set_sharp(picture, cx);
                }
                Err(code) => {
                    Job::start(PREVIEW_OPEN).failed(code);
                    let run = this.run.clone();
                    window.defer(cx, move |window, cx| run(Command::Tell("preview.no_detail"), window, cx));
                }
            });
        }));
    }

    fn wheel(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let at = event.position - panel::body(Kind::Picture, window).center();
        // One notch of a normal wheel is three lines and zooms by one step.
        self.zoom_by(zoom_of(event, ZOOM_STEP), at, window, cx);
        cx.stop_propagation();
    }

    /// The picture grows as much as the fingers on the touchpad move apart.
    fn pinch(&mut self, event: &PinchEvent, window: &mut Window, cx: &mut Context<Self>) {
        let at = event.position - panel::body(Kind::Picture, window).center();
        self.zoom_by((1. + event.delta).max(0.1), at, window, cx);
        cx.stop_propagation();
    }

    fn drag(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(from) = self.dragged_from else { return };
        // The button may have been let go outside the window.
        if event.pressed_button != Some(MouseButton::Left) {
            self.dragged_from = None;
            return;
        }
        self.dragged_from = Some(event.position);
        self.move_by(event.position - from, window, cx);
    }
}

impl Zoom for PictureView {
    fn percent(&self) -> u32 {
        (self.zoom * 100.).round() as u32
    }

    fn zoom_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.zoom_by(ZOOM_STEP, Point::default(), window, cx);
    }

    fn zoom_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.zoom_by(1. / ZOOM_STEP, Point::default(), window, cx);
    }

    fn fit(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        (self.zoom, self.moved) = (1., Point::default());
        cx.notify();
    }
}

impl Render for PictureView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Here, because zooming, a larger window and a picture that arrives late can all need them.
        self.get_more_pixels(window, cx);
        let body = panel::body(Kind::Picture, window).size;
        let shown = self.size(window);
        // The window may have become larger or smaller.
        self.keep_inside(window);
        let left = (body.width - shown.width) / 2. + self.moved.x;
        let top = (body.height - shown.height) / 2. + self.moved.y;
        // Not when zoomed, where the edge of the picture is out of sight, and not for a small one.
        let corners = if self.zoom == 1. && shown.width > px(200.) { CORNERS } else { 0. };
        draggable(
            div()
                .id("preview-picture")
                .role(Role::Image)
                .aria_label(t("preview.picture"))
                .relative()
                .size_full()
                .overflow_hidden()
                .on_scroll(cx.listener(Self::wheel))
                .on_pinch(cx.listener(Self::pinch))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &gpui::MouseDownEvent, _, _| this.dragged_from = Some(event.position)),
                )
                .on_mouse_move(cx.listener(Self::drag))
                .children(self.image.clone().map(|image| {
                    img(image).rounded(px(corners)).absolute().left(left).top(top).w(shown.width).h(shown.height)
                })),
        )
    }
}

#[cfg(test)]
#[path = "../../tests/unit/preview/picture.rs"]
pub mod tests;
