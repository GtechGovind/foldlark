//! "Why these files?" and the line at the bottom that explains, warns or offers Undo.

use backend_core::home::Never;
use gpui::{Context, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};
use gpui_component::{
    Sizable,
    button::{Button, ButtonVariants},
    live_region::LiveRegion,
    popover::Popover,
};

use super::{HomeView, draw::icon_button};
use crate::ui::{text::t, theme::colors};

/// Opens how the page is made, and every rule the user can take back.
pub(super) fn why(view: &HomeView, cx: &Context<HomeView>) -> impl IntoElement + use<> {
    let (rules, page) = (view.hidden.clone(), cx.entity());
    Popover::new("home-why")
        .anchor(gpui::Anchor::TopRight)
        .trigger(
            Button::new("home-why-button")
                .link()
                .label(t("home.why"))
                .h(px(28.))
                .text_size(px(13.))
                .text_color(colors(cx).accent_text),
        )
        .content(move |_, _, cx| {
            let muted = colors(cx).muted;
            let title = |key| div().font_weight(FontWeight::SEMIBOLD).child(t(key));
            div()
                .w(px(360.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .text_size(px(13.5))
                .child(t("home.why.text"))
                .child(title("home.why.hidden"))
                .when(rules.is_empty(), |list| list.child(div().text_color(muted).child(t("home.why.none"))))
                .when(!rules.is_empty(), |list| {
                    let rows = rules.iter().enumerate().map(|(row, (rule, name))| draw_rule(row, rule, name, &page));
                    list.child(div().id("home-rules").max_h(px(280.)).overflow_y_scroll().children(rows))
                })
        })
}

fn draw_rule(row: usize, rule: &Never, name: &SharedString, page: &Entity<HomeView>) -> impl IntoElement {
    let (rule, page) = (rule.clone(), page.downgrade());
    div().flex().items_center().gap(px(10.)).child(div().flex_1().min_w_0().truncate().child(name.clone())).child(
        Button::new(("home-rule", row))
            .ghost()
            .small()
            .h(px(28.))
            .label(t("home.why.again"))
            .accessibility_label(format!("{}: {name}", t("home.why.again")))
            .on_click(move |_, _, cx| {
                // The page may be closing. Then the rule stays as it is.
                let _ = page.update(cx, |page, cx| page.suggest_again(&rule, cx));
            }),
    )
}

impl HomeView {
    pub(super) fn draw_message(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let message = self.message.as_ref()?;
        let colors = colors(cx);
        let undo = message.undo.clone().map(|rule| {
            Button::new("home-undo")
                .ghost()
                .h(px(28.))
                .label(t("home.undo"))
                .text_color(colors.accent_text)
                .on_click(cx.listener(move |view, _, _, cx| view.suggest_again(&rule, cx)))
        });
        let close = icon_button("home-message-close", "close", t("home.close").into()).on_click(cx.listener(
            |view, _, _, cx| {
                view.message = None;
                cx.notify();
            },
        ));
        let line = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .max_w(px(640.))
            .pl(px(14.))
            .pr(px(6.))
            .py(px(6.))
            .rounded(px(9.))
            .border_1()
            .border_color(colors.line)
            .bg(colors.raised)
            .shadow_lg()
            .occlude()
            .text_size(px(13.5))
            .child(LiveRegion::new("home-message", message.text.clone()).min_w_0())
            .children(undo)
            .child(close);
        Some(div().absolute().bottom(px(16.)).left_0().right_0().px(px(16.)).flex().justify_center().child(line))
    }
}
