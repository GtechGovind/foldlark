//! The filter bar: typing narrows the rows.

use gpui::{
    AppContext, Context, Entity, Focusable, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, Subscription, Window, div, px,
};
use gpui_component::{
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
};

use super::FolderView;
use crate::ui::{
    icons::icon,
    text::{t, t_with},
    theme::colors,
};

pub struct FilterBar {
    input: Entity<InputState>,
    _events: [Subscription; 2],
}

impl FolderView {
    /// Opens the bar, or puts the keyboard back in it.
    pub(super) fn open_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.filter.is_none() {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(t("files.filter.placeholder")));
            let typed = cx.subscribe_in(&input, window, |this, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.look.filter = input.read(cx).value().to_string();
                    this.look_again(cx);
                }
                // Enter goes to the rows that are left.
                InputEvent::PressEnter { .. } => this.focus(window, cx),
                InputEvent::Focus | InputEvent::Blur => {}
            });
            let (this, box_focus) = (cx.weak_entity(), input.read(cx).focus_handle(cx));
            // The text box would keep Escape for itself.
            let escape = cx.intercept_keystrokes(move |event, window, cx| {
                if event.keystroke.key == "escape" && box_focus.is_focused(window) {
                    cx.stop_propagation();
                    // The pane may be closing.
                    let _ = this.update(cx, |this, cx| this.close_filter(window, cx));
                }
            });
            self.filter = Some(FilterBar { input, _events: [typed, escape] });
        }
        if let Some(bar) = &self.filter {
            bar.input.update(cx, |input, cx| {
                input.focus(window, cx);
                input.select_all(window, cx);
            });
        }
        cx.notify();
    }

    pub(super) fn close_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filter = None;
        self.focus(window, cx);
        if !self.look.filter.is_empty() {
            self.look.filter.clear();
            self.look_again(cx);
        }
        cx.notify();
    }

    pub(super) fn filter_bar(&self, bar: &FilterBar, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let hint = if self.rows.is_filter_bad {
            t("files.filter.unfinished").to_owned()
        } else if self.rows.filtered_out > 0 {
            t_with("files.filter.hides", self.rows.filtered_out)
        } else {
            String::new()
        };
        div()
            .id("filter")
            .role(Role::Search)
            .flex_none()
            .h(px(50.))
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(12.))
            .border_b_1()
            .border_color(colors.line)
            .child(
                Input::new(&bar.input)
                    .aria_label(t("files.filter"))
                    .prefix(icon("search", px(16.)).text_color(colors.muted))
                    .flex_1(),
            )
            .child(
                div()
                    .id("filter-hint")
                    .role(Role::Status)
                    .aria_label(hint.clone())
                    .text_size(px(12.5))
                    .text_color(colors.muted)
                    .child(hint),
            )
            .child(
                Button::new("close-filter")
                    .ghost()
                    .size(px(28.))
                    .accessibility_label(t("files.filter.clear"))
                    .child(icon("close", px(14.)).text_color(colors.muted))
                    .on_click(cx.listener(|this, _, window, cx| this.close_filter(window, cx))),
            )
    }
}
