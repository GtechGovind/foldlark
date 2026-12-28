//! A small picture of the app on the page "Look". It follows every slider at once.

use std::path::Path;

use gpui::{
    AnyElement, App, Bounds, Context, FontWeight, IntoElement, ParentElement, PathBuilder, Pixels, Rgba, Styled,
    Window, canvas, div, point, prelude::FluentBuilder, px,
};

use super::SettingsView;
use crate::files::file_icon;
use crate::ui::{
    icons::{folder, icon},
    text::t,
    theme::{colors, shadow, sizes},
};

const HEIGHT: Pixels = px(330.);
const ROUND: Pixels = px(16.);

impl SettingsView {
    pub(super) fn sample(&self, cx: &mut Context<Self>) -> AnyElement {
        let (colors, sizes) = (colors(cx), sizes(cx));
        let sheet = |side: f32, top: f32, color: Rgba| {
            div().absolute().left(px(side)).right(px(side)).top(px(top)).rounded(px(sizes.corners * 0.9)).bg(color)
        };
        let names = ["a.docx", "a.jpg", "a.xlsx", "a.pdf"];
        let mut icons = names.map(|name| file_icon(Path::new(name), 22., cx));
        // A picture shows itself in a list, here a sun.
        let sun = div().absolute().left(px(4.)).top(px(4.)).size(px(6.)).rounded_full().bg(colors.panel);
        icons[1] =
            div().relative().w(px(22.)).h(px(16.)).rounded(px(4.)).bg(colors.image).child(sun).into_any_element();
        let icons = std::iter::once(folder(px(22.), cx).into_any_element()).chain(icons);
        let rows = icons.zip([90., 120., 74., 104., 86.]).enumerate().map(|(number, (icon, width))| {
            div()
                .h(px(sizes.row * 0.85))
                .flex_none()
                .px(px(10.))
                .flex()
                .items_center()
                .gap(px(10.))
                .rounded(px(9.))
                .when(number == 1, |row| row.bg(colors.selected))
                .child(icon)
                .child(div().w(px(width)).h(px(8.)).rounded(px(4.)).bg(Rgba { a: 0.55, ..colors.muted }))
        });
        let head = div()
            .px(px(8.))
            .pb(px(10.))
            .flex()
            .items_center()
            .text_size(px(sizes.text + 3.))
            .font_weight(FontWeight(680.))
            .child(div().flex_1().child(t("settings.sample.folder")))
            .child(
                div()
                    .w(px(30.))
                    .h(px(26.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.))
                    .bg(colors.accent)
                    .child(icon("plus", px(15.)).text_color(colors.on_accent)),
            );
        div()
            .relative()
            .h(HEIGHT)
            .overflow_hidden()
            .rounded(ROUND)
            .bg(colors.frame)
            .child(canvas(|_, _, _| (), |area, (), window, cx| paint_hills(area, window, cx)).absolute().size_full())
            .child(sheet(44., 30., colors.behind[0]).h(px(60.)).shadow(shadow(false, cx)))
            .child(sheet(32., 50., colors.behind[1]).h(px(60.)).shadow(shadow(false, cx)))
            .child(
                sheet(20., 70., colors.panel)
                    .bottom(px(24.))
                    .px(px(10.))
                    .py(px(16.))
                    .overflow_hidden()
                    .shadow(shadow(true, cx))
                    .child(head)
                    .children(rows),
            )
            .into_any_element()
    }
}

/// A soft landscape, as a desktop behind the glass. Its last hill has the round corners of the box.
fn paint_hills(area: Bounds<Pixels>, window: &mut Window, cx: &App) {
    let colors = colors(cx);
    let at = |x: f32, y: f32| area.origin + point(area.size.width * x, area.size.height * y);
    let mut far = PathBuilder::fill();
    far.move_to(at(0., 0.65));
    for (x, y) in [(0.25, 0.35), (0.47, 0.6), (0.66, 0.25), (1., 0.65), (1., 0.8), (0., 0.8)] {
        far.line_to(at(x, y));
    }
    far.close();
    let mut near = PathBuilder::fill();
    near.move_to(at(0., 0.8));
    for (x, y) in [(0.28, 0.6), (0.56, 0.77), (1., 0.6)] {
        near.line_to(at(x, y));
    }
    let (left, right, down, round) = (area.left(), area.right(), area.bottom(), ROUND);
    near.line_to(point(right, down - round));
    near.curve_to(point(right - round, down), point(right, down));
    near.line_to(point(left + round, down));
    near.curve_to(point(left, down - round), point(left, down));
    near.close();
    for (path, strength) in [(far, 0.18), (near, 0.34)] {
        // A shape that cannot be made is only a hill less.
        if let Ok(path) = path.build() {
            window.paint_path(path, Rgba { a: strength, ..colors.muted });
        }
    }
}
