//! Plays a sound or a video, with its controls.

use std::{cell::Cell, rc::Rc, sync::Arc};

use backend_engine::media::{OpenMedia, PlayEvent, Player};
use gpui::{
    Context, Entity, MouseButton, RenderImage, Role, Subscription, Task, Window, WindowVisibility, div, img,
    prelude::*, px, size,
};
use gpui_component::slider::{Slider, SliderEvent, SliderState};

use super::{
    panel::{self, CORNERS, Kind},
    pixels::to_image,
};
use crate::{
    app::Backend,
    ui::{controls::icon_button, icons::icon, text::t, theme::colors, touch::draggable},
};

/// Height of the controls below the picture.
const CONTROLS: f32 = 58.;
/// Seconds that a key jumps, and how much louder a key makes it.
const JUMP: f64 = 5.;
const LOUDER: f32 = 0.1;
/// Larger pictures are only made smaller again by the screen.
const MOST_SIDE: f32 = 3840.;

/// How loud it is, from 0 to 1. All sounds that the preview shows share it.
pub type Volume = Rc<Cell<f32>>;

pub struct PlayerView {
    media: OpenMedia,
    /// `None` when Windows had no thread to spare.
    player: Option<Player>,
    image: Option<Arc<RenderImage>>,
    is_playing: bool,
    /// It stopped because the window was hidden, and goes on when that is over.
    waits_for_window: bool,
    /// The second that is seen or heard now.
    at: f64,
    place: Entity<SliderState>,
    /// The user holds the slider, so it does not follow the sound.
    is_dragged: bool,
    volume: Volume,
    is_muted: bool,
    loudness: Entity<SliderState>,
    problem: Option<&'static str>,
    _playing: Task<()>,
    _events: [Subscription; 4],
}

impl PlayerView {
    /// Starts playing at once.
    pub fn new(media: OpenMedia, volume: Volume, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let place = cx.new(|_| SliderState::new().min(0.).max((media.facts.seconds as f32).max(0.1)).step(0.05));
        let loudness = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.01).default_value(volume.get()));
        let started = Backend::engine(cx).media.play(&media, Self::room(window), volume.get());
        let (player, events) = started.ok().unzip();
        let playing = cx.spawn_in(window, async move |this, cx| {
            let Some(events) = events else { return };
            while let Some(event) = events.next().await {
                // An error means that the preview has closed.
                if this.update_in(cx, |this, window, cx| this.hear(event, window, cx)).is_err() {
                    return;
                }
            }
        });
        let moved = cx.subscribe(&place, |this, _, event: &SliderEvent, cx| {
            let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
            this.is_dragged = matches!(event, SliderEvent::Change(_));
            this.seek(f64::from(value.start()), cx);
        });
        let turned = cx.subscribe(&loudness, |this, _, event: &SliderEvent, cx| {
            let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
            this.is_muted = false;
            this.set_volume(value.start(), cx);
        });
        let hidden = cx.observe_window_visibility(window, |this, visibility, _, cx| {
            this.window_changed(visibility == WindowVisibility::Hidden, cx);
        });
        // GPUI keeps drawn pictures in graphics memory until it is told.
        let released = cx.on_release(|this, cx| {
            if let Some(image) = this.image.take() {
                cx.drop_image(image, None);
            }
        });
        let mut this = Self {
            media,
            problem: player.is_none().then_some("no_thread"),
            player,
            image: None,
            is_playing: false,
            waits_for_window: false,
            at: 0.,
            place,
            is_dragged: false,
            volume,
            is_muted: false,
            loudness,
            _playing: playing,
            _events: [moved, turned, hidden, released],
        };
        this.play(cx);
        this
    }

    /// The pixels that a picture has room for.
    fn room(window: &Window) -> (u32, u32) {
        let body = panel::body(Kind::Wide, window).size;
        let pixels = |side: f32| (side * window.scale_factor()).clamp(2., MOST_SIDE) as u32;
        (pixels(f32::from(body.width)), pixels(f32::from(body.height) - CONTROLS))
    }

    pub fn resize(&mut self, window: &Window) {
        if let Some(player) = &self.player {
            let (width, height) = Self::room(window);
            player.set_size(width, height);
        }
    }

    /// The size of the picture, and the seconds if they are known.
    pub fn facts(&self) -> (Option<(u32, u32)>, Option<f64>) {
        (self.media.facts.picture, self.has_end().then_some(self.media.facts.seconds))
    }

    fn has_end(&self) -> bool {
        self.media.facts.seconds > 0.
    }

    /// Why it cannot go on.
    pub fn problem(&self) -> Option<&'static str> {
        self.problem
    }

    fn hear(&mut self, event: PlayEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            PlayEvent::Picture(at, picture) => {
                self.at = at;
                if let Some(old) = std::mem::replace(&mut self.image, to_image(picture)) {
                    cx.drop_image(old, Some(window));
                }
            }
            PlayEvent::At(at) => self.at = at,
            PlayEvent::End => {
                self.is_playing = false;
                self.at = if self.has_end() { self.media.facts.seconds } else { self.at };
            }
            PlayEvent::Problem(code) => (self.problem, self.is_playing) = (Some(code), false),
        }
        if !self.is_dragged {
            let at = self.at as f32;
            self.place.update(cx, |place, cx| place.set_value(at, window, cx));
        }
        cx.notify();
    }

    fn play(&mut self, cx: &mut Context<Self>) {
        if let Some(player) = &self.player {
            player.play();
            self.is_playing = true;
            cx.notify();
        }
    }

    fn pause(&mut self, cx: &mut Context<Self>) {
        if let Some(player) = &self.player {
            player.pause();
            self.is_playing = false;
            cx.notify();
        }
    }

    fn toggle(&mut self, cx: &mut Context<Self>) {
        self.waits_for_window = false;
        if self.is_playing { self.pause(cx) } else { self.play(cx) }
    }

    /// Nobody sees a video in a hidden window, so it waits. A sound goes on.
    fn window_changed(&mut self, is_hidden: bool, cx: &mut Context<Self>) {
        if is_hidden && self.is_playing && self.media.facts.picture.is_some() {
            self.pause(cx);
            self.waits_for_window = true;
        } else if !is_hidden && std::mem::take(&mut self.waits_for_window) {
            self.play(cx);
        }
    }

    fn seek(&mut self, second: f64, cx: &mut Context<Self>) {
        let end = if self.has_end() { self.media.facts.seconds } else { f64::MAX };
        self.at = second.clamp(0., end);
        if let Some(player) = &self.player {
            player.seek(self.at);
        }
        cx.notify();
    }

    fn set_volume(&mut self, volume: f32, cx: &mut Context<Self>) {
        self.volume.set(volume.clamp(0., 1.));
        self.tell_volume(cx);
    }

    fn mute(&mut self, cx: &mut Context<Self>) {
        self.is_muted = !self.is_muted;
        self.tell_volume(cx);
    }

    fn tell_volume(&self, cx: &mut Context<Self>) {
        if let Some(player) = &self.player {
            player.set_volume(if self.is_muted { 0. } else { self.volume.get() });
        }
        cx.notify();
    }

    fn louder(&mut self, by: f32, window: &mut Window, cx: &mut Context<Self>) {
        self.is_muted = false;
        self.set_volume(self.volume.get() + by, cx);
        let volume = self.volume.get();
        self.loudness.update(cx, |loudness, cx| loudness.set_value(volume, window, cx));
    }

    /// Returns whether the key did something here.
    pub fn key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match key {
            "k" => self.toggle(cx),
            "m" if self.media.facts.has_sound => self.mute(cx),
            "up" if self.media.facts.has_sound => self.louder(LOUDER, window, cx),
            "down" if self.media.facts.has_sound => self.louder(-LOUDER, window, cx),
            // With Shift. Alone they go to another file.
            "left" => self.seek(self.at - JUMP, cx),
            "right" => self.seek(self.at + JUMP, cx),
            "home" => self.seek(0., cx),
            "end" if self.has_end() => self.seek(self.media.facts.seconds, cx),
            _ => return false,
        }
        true
    }

    fn controls(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = colors(cx).muted;
        let play = match self.is_playing {
            true => icon_button("preview-play", "pause", t("preview.pause")),
            false => icon_button("preview-play", "play", t("preview.play")),
        };
        let time = match self.has_end() {
            true => format!("{} / {}", clock(self.at), clock(self.media.facts.seconds)),
            false => clock(self.at),
        };
        let is_silent = self.is_muted || self.volume.get() == 0.;
        let (sign, words) = if is_silent { ("volume-off", "preview.unmute") } else { ("volume", "preview.mute") };
        div()
            .id("preview-controls")
            .role(Role::Group)
            .aria_label(t("preview.controls"))
            .h(px(CONTROLS))
            .flex_none()
            .w_full()
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(12.))
            // Pressing the picture plays and pauses. Beside a button nothing happens.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                play.debug_selector(|| "preview-play".into()).on_click(cx.listener(|this, _, _, cx| this.toggle(cx))),
            )
            .child(match self.has_end() {
                true => div()
                    .flex_1()
                    .child(draggable(Slider::new(&self.place).accessibility_label(t("preview.position"))))
                    .into_any_element(),
                false => div().flex_1().into_any_element(),
            })
            .child(div().id("preview-time").role(Role::Label).aria_label(time.clone()).text_color(muted).child(time))
            .when(self.media.facts.has_sound, |controls| {
                controls
                    .child(
                        icon_button("preview-mute", sign, t(words))
                            .on_click(cx.listener(|this, _, _, cx| this.mute(cx))),
                    )
                    .child(
                        div()
                            .w(px(90.))
                            .child(draggable(Slider::new(&self.loudness).accessibility_label(t("preview.volume")))),
                    )
            })
    }
}

/// Such as "3:07" or "1:02:30".
pub fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.) as u64;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

impl Render for PlayerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = colors(cx);
        let body = panel::body(Kind::Wide, window).size;
        let room = size(f32::from(body.width), (f32::from(body.height) - CONTROLS).max(1.));
        let picture = match (self.media.facts.picture, self.image.clone()) {
            (None, _) => Some(icon("music", px(72.)).text_color(colors.muted).into_any_element()),
            (_, None) => None,
            (Some((width, height)), Some(image)) => {
                let (width, height) = (width.max(1) as f32, height.max(1) as f32);
                let scale = (room.width / width).min(room.height / height);
                Some(img(image).w(px(width * scale)).h(px(height * scale)).rounded(px(CORNERS)).into_any_element())
            }
        };
        div()
            .debug_selector(|| "preview-player".into())
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("preview-stage")
                    .role(Role::Image)
                    .aria_label(t(if self.media.facts.picture.is_some() { "preview.video" } else { "preview.sound" }))
                    .h(px(room.height))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .children(picture)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle(cx))),
            )
            .child(self.controls(cx))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/preview/player.rs"]
pub mod tests;
