//! How long the window takes to draw, in a corner of it. Only when the user turned it on.

use std::{
    cell::RefCell,
    collections::VecDeque,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{App, Div, IntoElement, ParentElement, Styled, canvas, div, px};

use crate::ui::{
    text::{decimal, t},
    theme::{MONO, colors, letters},
};

/// Two seconds of movement.
const KEEP: usize = 120;

/// The newest frames, the last one at the end.
#[derive(Clone, Default)]
pub struct FrameTimes(Rc<RefCell<VecDeque<Duration>>>);

impl FrameTimes {
    /// Shows the frames before this one, and measures this one from `started` until everything is painted.
    /// Must be the last child of the window.
    pub fn draw(&self, started: Instant, cx: &App) -> Div {
        let (colors, times) = (colors(cx), self.clone());
        let end = canvas(|_, _, _| {}, move |_, (), _, _| times.add(started.elapsed()));
        div()
            .absolute()
            .right(px(16.))
            .bottom(px(16.))
            .px(px(10.))
            .py(px(4.))
            .rounded(px(8.))
            .bg(colors.text)
            .text_color(colors.panel)
            .font_family(MONO)
            .text_size(letters(12., cx))
            .child(self.words())
            .child(end.absolute().size_0().into_any_element())
    }

    fn add(&self, time: Duration) {
        let mut times = self.0.borrow_mut();
        if times.len() == KEEP {
            times.pop_front();
        }
        times.push_back(time);
    }

    /// Such as "2.1 ms, slowest 7.9 ms".
    fn words(&self) -> String {
        let times = self.0.borrow();
        let text = |time: Option<&Duration>| decimal(time.map_or(0., |time| time.as_secs_f64() * 1000.), 1);
        let words = t("window.frame_times").replacen("{last}", &text(times.back()), 1);
        words.replacen("{slowest}", &text(times.iter().max()), 1)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/window/frame_times.rs"]
mod tests;
