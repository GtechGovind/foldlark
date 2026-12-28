//! The filter bar: typing narrows the rows.

use gpui::{
    AppContext, Context, Entity, Focusable, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, Subscription, Window, div, px,
};
use gpui_component::input::{Input, InputEvent, InputState};

use super::FolderView;
use crate::ui::{
    controls::icon_button,
    icons::icon,
    text::{number, t, t_with},
    theme::colors,
};

pub struct FilterBar {
    input: Entity<InputState>,
    _events: [Subscription; 2],
}

impl FolderView {
    /// In the language of now.
    pub fn name_filter(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(bar) = &self.filter {
            bar.input.update(cx, |input, cx| input.set_placeholder(t("files.filter.placeholder"), window, cx));
        }
    }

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
            // The text box would keep these for itself. Down goes to the rows, as Enter does.
            let escape = cx.intercept_keystrokes(move |event, window, cx| {
                let key = event.keystroke.key.as_str();
                if matches!(key, "escape" | "down") && box_focus.is_focused(window) {
                    cx.stop_propagation();
                    // The pane may be closing.
                    let _ = this.update(cx, |this, cx| match key {
                        "down" => this.focus(window, cx),
                        _ => this.close_filter(window, cx),
                    });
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

    /// Opens the bar with the letters that were typed in the list. The next ones go there by themselves.
    pub(super) fn type_to_filter(&mut self, letters: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open_filter(window, cx);
        let Some(bar) = &self.filter else { return };
        // The old text is selected, so this takes its place.
        bar.input.update(cx, |input, cx| input.replace(letters.to_owned(), window, cx));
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

    pub(super) fn filter_bar(
        &self,
        bar: &FilterBar,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let hint = if self.rows.is_filter_bad {
            t("files.filter.unfinished").to_owned()
        } else if self.rows.filtered_out > 0 {
            t_with("files.filter.hidden", number(self.rows.filtered_out))
        } else {
            String::new()
        };
        div()
            .id("filter")
            .role(Role::Search)
            .flex_none()
            .h(px(40.))
            .mx(px(self.edge()))
            .mb(px(6.))
            .flex()
            .items_center()
            .gap(px(8.))
            .pl(px(12.))
            .pr(px(4.))
            .rounded(px(11.))
            .border_2()
            .border_color(if bar.input.focus_handle(cx).is_focused(window) { colors.accent } else { colors.line })
            .child(icon("filter", px(19.)).text_color(colors.accent_text))
            .child(
                Input::new(&bar.input)
                    .aria_label(t("files.filter"))
                    .appearance(false)
                    .px_0()
                    .text_size(px(self.text))
                    .font_weight(gpui::FontWeight(560.))
                    .flex_1(),
            )
            .child(
                div()
                    .id("filter-hint")
                    .role(Role::Status)
                    .aria_label(hint.clone())
                    .flex_none()
                    .text_size(px(self.text - 1.))
                    .text_color(colors.muted)
                    .child(hint),
            )
            .child(
                icon_button("close-filter", "close", t("files.filter.clear"))
                    .size(px(30.))
                    .on_click(cx.listener(|this, _, window, cx| this.close_filter(window, cx))),
            )
    }
}
