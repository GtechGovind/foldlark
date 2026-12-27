//! Every shortcut on one page, read from the one list of actions.

use backend_core::actions::{ACTIONS, Area, shortcuts};
use gpui::{App, IntoElement, ParentElement, Styled, Window, div, px};
use gpui_component::{WindowExt, scroll::ScrollableElement};

use crate::ui::{
    text::{shortcut, t},
    theme::{MONO, colors},
};

const WIDTH: f32 = 760.;

pub fn show_help(window: &mut Window, cx: &mut App) {
    window.open_dialog(cx, |dialog, window, cx| {
        let tallest = window.viewport_size().height * 0.7;
        dialog.title(t("action.show_help")).w(px(WIDTH)).child(
            div()
                .max_h(tallest)
                .child(
                    div()
                        .flex()
                        .gap(px(36.))
                        .pt(px(6.))
                        .child(column("settings.help.files", Area::Files, cx))
                        .child(column("settings.help.window", Area::Window, cx)),
                )
                .overflow_y_scrollbar(),
        )
    });
}

fn column(title: &'static str, area: Area, cx: &App) -> impl IntoElement + use<> {
    let colors = colors(cx);
    let rows = ACTIONS.iter().filter(|action| action.area == area && action.shortcut.is_some()).map(|action| {
        let keys = shortcuts(action.id).map(|keys| {
            div()
                .flex_none()
                .px(px(6.))
                .rounded(px(5.))
                .border_1()
                .border_color(colors.line)
                .font_family(MONO)
                .text_size(px(12.))
                .text_color(colors.muted)
                .child(shortcut(&keys))
        });
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .h(px(30.))
            .text_size(px(13.))
            .child(div().flex_1().min_w_0().truncate().child(t(action.name)))
            .children(keys)
    });
    div()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .pb(px(6.))
                .text_size(px(12.5))
                .font_weight(gpui::FontWeight(600.))
                .text_color(colors.muted)
                .child(t(title)),
        )
        .children(rows)
}
