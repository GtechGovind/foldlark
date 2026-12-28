//! A long list with one line under the keyboard, as the pages of the tools share it.

use std::ops::Range;

use gpui::{
    AnyElement, App, Context, Div, FocusHandle, KeyDownEvent, Pixels, Role, ScrollStrategy, SharedString, Stateful,
    UniformListScrollHandle, Window, div, prelude::*, px, uniform_list,
};
use gpui_component::scroll::Scrollbar;

use super::page::row_for;
use crate::ui::{
    theme::{colors, letters},
    touch,
};

/// How high each line is. It grows with the text and for a finger.
pub fn line_height(cx: &App) -> Pixels {
    px(touch::target(letters(48., cx).into()))
}

/// A line of a text.
fn thin_height(cx: &App) -> Pixels {
    letters(24., cx)
}

/// A line needs as much for more than its name.
const WIDE: Pixels = px(480.);

pub struct Rows {
    /// The line with the keyboard.
    pub at: usize,
    pub focus: FocusHandle,
    scroll: UniformListScrollHandle,
}

impl Rows {
    pub fn new(cx: &App) -> Self {
        Self { at: 0, focus: cx.focus_handle(), scroll: UniformListScrollHandle::new() }
    }

    /// Moves with the arrow keys and their neighbours. False when the key means something else.
    /// `can_stop` is false for titles.
    pub fn key(&mut self, event: &KeyDownEvent, count: usize, can_stop: impl Fn(usize) -> bool) -> bool {
        let (Some(to), Some(last)) = (row_for(event, self.at), count.checked_sub(1)) else { return false };
        // From both ends it looks inwards for a line where it can stop.
        let is_down = to == 0 || to > self.at && to != usize::MAX;
        let to = to.min(last);
        let further =
            if is_down { (to..count).find(|at| can_stop(*at)) } else { (0..=to).rev().find(|at| can_stop(*at)) };
        if let Some(to) = further {
            self.at = to;
            // The title above the first line comes into sight too.
            let shown = if to > 0 && !can_stop(to - 1) { to - 1 } else { to };
            self.scroll.scroll_to_item(shown, ScrollStrategy::Nearest);
            self.scroll.scroll_to_item(to, ScrollStrategy::Nearest);
        }
        true
    }

    /// Whether a line has room for more than its name. Known while the lines are drawn.
    pub fn are_wide(&self) -> bool {
        self.scroll.0.borrow().base_handle.bounds().size.width >= WIDE
    }

    /// Goes to a line, with some lines around it in sight.
    pub fn go(&mut self, to: usize) {
        self.at = to;
        self.scroll.scroll_to_item(to, ScrollStrategy::Center);
    }

    /// Stays on a line that exists after the lines have changed.
    pub fn settle(&mut self, count: usize, can_stop: impl Fn(usize) -> bool) {
        let at = self.at.min(count.saturating_sub(1));
        self.at = (at..count).chain((0..at).rev()).find(|at| can_stop(*at)).unwrap_or(0);
    }

    /// The list itself. `draw` makes the lines, each as high as [`line_height`].
    pub fn list<T: 'static>(
        &self,
        name: impl Into<SharedString>,
        count: usize,
        draw: impl Fn(&mut T, Range<usize>, &mut Window, &mut Context<T>) -> Vec<AnyElement> + 'static,
        cx: &mut Context<T>,
    ) -> Stateful<Div> {
        div()
            .id("tool-rows")
            .debug_selector(|| "tool-rows".into())
            .role(Role::ListBox)
            .aria_label(name.into())
            .aria_size_of_set(count)
            .track_focus(&self.focus)
            .tab_index(0)
            .flex_1()
            .min_h(line_height(cx) * 2.)
            .relative()
            .child(uniform_list("tool-lines", count, cx.processor(draw)).track_scroll(&self.scroll).size_full())
            .child(Scrollbar::vertical(&self.scroll))
    }

    /// One line of a text, without room around it.
    pub fn thin_line(&self, at: usize, name: impl Into<SharedString>, window: &Window, cx: &App) -> Stateful<Div> {
        self.line(at, name, false, window, cx).h(thin_height(cx)).gap(px(8.)).px(px(4.)).rounded(px(4.))
    }

    /// One line, with a frame when the keyboard is on it.
    pub fn line(
        &self,
        at: usize,
        name: impl Into<SharedString>,
        is_on: bool,
        window: &Window,
        cx: &App,
    ) -> Stateful<Div> {
        let colors = colors(cx);
        let has_keyboard = self.at == at;
        let shows_it = has_keyboard && self.focus.is_focused(window) && window.last_input_was_keyboard();
        div()
            .id(("tool-line", at))
            .debug_selector(move || format!("tool-line-{at}"))
            .role(Role::ListBoxOption)
            .aria_label(name.into())
            .aria_selected(is_on)
            .aria_position_in_set(at + 1)
            .when(has_keyboard, |line| line.aria_active_descendant())
            .w_full()
            .h(line_height(cx))
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(12.))
            .rounded(px(11.))
            .border_2()
            .border_color(if shows_it { colors.accent_text.into() } else { gpui::transparent_black() })
            .hover(|line| line.bg(colors.raised))
    }
}
