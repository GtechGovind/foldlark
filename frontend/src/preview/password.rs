//! Asks for the password of a protected file. It is given to the engine and kept nowhere.

use gpui::{Context, Entity, EventEmitter, Focusable, FontWeight, Role, Subscription, Window, div, prelude::*, px};
use gpui_component::input::{Input, InputEvent, InputState};

use crate::ui::{
    controls::text_button,
    icons::icon,
    text::t,
    theme::{colors, letters},
};

pub struct PasswordView {
    input: Entity<InputState>,
    is_wrong: bool,
    /// The file is being opened with it.
    is_trying: bool,
    _events: [Subscription; 2],
}

/// What the user wants to do about the question.
pub enum PasswordEvent {
    Try(String),
    Close,
}

impl EventEmitter<PasswordEvent> for PasswordView {}

impl PasswordView {
    pub fn new(is_wrong: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).masked(true).placeholder(t("preview.password")));
        input.update(cx, |input, cx| input.focus(window, cx));
        let typed = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, _, cx| match event {
            InputEvent::Change => {
                this.is_wrong = false;
                cx.notify();
            }
            InputEvent::PressEnter { .. } => this.give(cx),
            InputEvent::Focus | InputEvent::Blur => {}
        });
        let (this, focus) = (cx.weak_entity(), input.read(cx).focus_handle(cx));
        // The text box would keep Escape for itself.
        let escape = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key == "escape" && focus.is_focused(window) {
                cx.stop_propagation();
                // The preview may be closing.
                let _ = this.update(cx, |_, cx| cx.emit(PasswordEvent::Close));
            }
        });
        Self { input, is_wrong, is_trying: false, _events: [typed, escape] }
    }

    fn give(&mut self, cx: &mut Context<Self>) {
        let password = self.input.read(cx).value().to_string();
        if password.is_empty() || self.is_trying {
            return;
        }
        self.is_trying = true;
        cx.emit(PasswordEvent::Try(password));
        cx.notify();
    }
}

impl Render for PasswordView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = colors(cx);
        let words = t(if self.is_wrong { "preview.password_wrong" } else { "preview.password_wanted" });
        let give = text_button("preview-unlock", t("preview.unlock"), true, cx)
            .debug_selector(|| "preview-unlock".into())
            .loading(self.is_trying)
            .on_click(cx.listener(|this, _, _, cx| this.give(cx)));
        let line = if self.is_wrong { colors.danger } else { colors.line };
        div()
            .id("preview-password")
            .debug_selector(|| "preview-password".into())
            .role(Role::Group)
            .aria_label(words)
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(16.))
            .px(px(20.))
            .child(icon("lock", px(40.)).text_color(colors.muted))
            .child(
                div()
                    .id("preview-password-words")
                    .role(Role::Status)
                    .aria_label(words)
                    .text_center()
                    .text_size(letters(16., cx))
                    .font_weight(FontWeight(640.))
                    .child(words),
            )
            .child(
                div()
                    .w(px(360.))
                    .max_w_full()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .h(px(38.))
                            .px(px(10.))
                            .flex()
                            .items_center()
                            .rounded(px(11.))
                            .border_1()
                            .border_color(line)
                            .bg(colors.panel)
                            .child(Input::new(&self.input).aria_label(t("preview.password")).appearance(false).px_0()),
                    )
                    .child(give),
            )
    }
}
