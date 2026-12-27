//! The line at the bottom that explains, warns or offers Undo.

use gpui::{Context, IntoElement, ParentElement, Styled, div, prelude::*, px};
use gpui_component::live_region::LiveRegion;

use super::HomeView;
use crate::ui::{
    controls::{icon_button, text_button},
    text::t,
    theme::{colors, shadow},
};

impl HomeView {
    pub(super) fn draw_message(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let message = self.message.as_ref()?;
        let colors = colors(cx);
        let undo = message.undo.clone().map(|rule| {
            text_button("home-undo", t("home.undo"), false, cx)
                .on_click(cx.listener(move |view, _, _, cx| view.suggest_again(&rule, cx)))
        });
        let close =
            icon_button("home-message-close", "close", t("home.close")).on_click(cx.listener(|view, _, _, cx| {
                view.message = None;
                cx.notify();
            }));
        let line = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .max_w(px(640.))
            .pl(px(18.))
            .pr(px(8.))
            .py(px(8.))
            .rounded(px(16.))
            .bg(colors.panel)
            .shadow(shadow(true, cx))
            .occlude()
            .child(LiveRegion::new("home-message", message.text.clone()).min_w_0())
            .children(undo)
            .child(close);
        Some(div().absolute().bottom(px(16.)).left_0().right_0().px(px(16.)).flex().justify_center().child(line))
    }
}
