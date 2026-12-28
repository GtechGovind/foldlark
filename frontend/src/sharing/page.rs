//! The page for a phone's browser: its QR code, and how far it is.

use std::{
    rc::Rc,
    time::{Duration, SystemTime},
};

use backend_core::items::ItemPath;
use backend_engine::sharing::{Page as Open, Step};
use gpui::{
    AnyElement, Bounds, ClipboardItem, Context, IntoElement, Pixels, Role, Task, Window, canvas, div, fill, point,
    prelude::*, px, rgb, size,
};

use super::{Sharing, words, work::part};
use crate::{
    app::{Backend, Command},
    files::words::clock,
    transfers::parts::{bar, row, small_button, text, word},
    ui::{
        controls::text_button,
        icons::icon,
        motion,
        text::{t, t_with},
        theme::{QR, colors, letters},
    },
};

/// The side of the picture with its white edge, which cameras need.
const PICTURE: f32 = 196.;
const EDGE: usize = 4;
const FIREWALL: &str = "windowsdefender://network";

pub struct Page {
    /// Without any, the phone gives files to this PC.
    items: Rc<[ItemPath]>,
    open: Option<Open>,
    closes: SystemTime,
    /// The phone that opened it.
    pub by: Option<String>,
    /// Shown on the phone too.
    pub code: String,
    pub step: Option<Step>,
    pub problem: Option<String>,
    pub has_ended: bool,
    pub reader: Task<()>,
}

impl Page {
    pub fn new(items: Rc<[ItemPath]>) -> Self {
        Self {
            items,
            open: None,
            closes: SystemTime::now(),
            by: None,
            code: String::new(),
            step: None,
            problem: None,
            has_ended: false,
            reader: Task::ready(()),
        }
    }

    pub fn opened(&mut self, open: Open) {
        self.closes = SystemTime::now() + Duration::from_secs(open.open_for);
        self.open = Some(open);
    }

    pub fn is_moving(&self) -> bool {
        !self.has_ended && matches!(self.step, Some(Step::Moving { .. }))
    }

    /// What it does now, and a longer line about it.
    pub fn told(&self) -> (String, String) {
        let by = self.by.as_deref().map(words::phone).unwrap_or_default();
        let both = || t_with("sharing.page.code", &self.code);
        match (&self.problem, &self.by, &self.step) {
            (Some(code), ..) => (t("sharing.page.failed").into(), words::problem(code).into()),
            (_, _, Some(Step::Done { .. })) => (t_with("sharing.sent_to", by), words::items(&self.items)),
            (_, Some(_), Some(Step::Failed(code))) => (t_with("sharing.not_sent_to", by), words::problem(code).into()),
            (_, Some(_), _) if self.has_ended => (t("sharing.page.closed").into(), t("sharing.page.closed.why").into()),
            (_, None, _) if self.has_ended => (t("sharing.page.closed").into(), t("sharing.page.unused").into()),
            (_, _, Some(Step::Moving { done, total })) => {
                (t_with("sharing.sending_to", by), words::moved(*done, *total))
            }
            (_, Some(_), _) => (t_with("sharing.page.opened", by), both()),
            (_, None, _) => (t("sharing.page").into(), String::new()),
        }
    }

    pub fn part(&self) -> f32 {
        self.step.as_ref().map_or(0., part)
    }

    fn is_good(&self) -> bool {
        self.problem.is_none() && matches!(self.step, Some(Step::Done { .. }))
    }
}

impl Sharing {
    pub(super) fn draw_page(&self, page: &Page, cx: &Context<Self>) -> AnyElement {
        match &page.open {
            Some(open) if page.by.is_none() && !page.has_ended && page.problem.is_none() => {
                self.draw_code(page, open, cx).into_any_element()
            }
            _ => self.draw_state(page, cx).into_any_element(),
        }
    }

    fn draw_code(&self, page: &Page, open: &Open, cx: &Context<Self>) -> impl IntoElement + use<> {
        let muted = colors(cx).muted;
        let until = clock(page.closes, Backend::engine(cx).files.clock_offset());
        let (does, address) =
            (if page.items.is_empty() { "sharing.page.give" } else { "sharing.page.take" }, &open.address);
        let address = address.clone();
        let line = |id, line: String| text(id, line).text_color(muted).text_size(letters(13., cx));
        div()
            .id("sharing-page")
            .debug_selector(|| "sharing-page".into())
            .role(Role::Group)
            .aria_label(t("sharing.page"))
            .flex()
            .flex_none()
            .gap(px(16.))
            .p(px(12.))
            .child(picture(open.picture.clone()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(text("sharing-page-does", t(does)).font_weight(gpui::FontWeight(600.)))
                    .child(line("sharing-page-until", t_with("sharing.page.until", until)))
                    .child(line("sharing-page-safe", t("sharing.page.safe").into()))
                    .child(line("sharing-page-help", t("sharing.page.help").into()))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .ml(px(-8.))
                            .child(
                                word("sharing-copy", t("sharing.page.copy"), t("sharing.page.copy"), cx)
                                    .debug_selector(|| "sharing-copy".into())
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(address.clone()));
                                        this.run(Command::Tell("sharing.page.copied"), window, cx);
                                    })),
                            )
                            .child(
                                word("sharing-firewall", t("sharing.page.firewall"), t("sharing.page.firewall"), cx)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.run(Command::OpenSettingsPage(FIREWALL), window, cx);
                                    })),
                            )
                            .child(
                                word("sharing-page-stop", t("sharing.page.stop"), t("sharing.page.stop"), cx)
                                    .debug_selector(|| "sharing-page-stop".into())
                                    .on_click(self.press(cx, |this, cx| this.close_page(cx))),
                            ),
                    ),
            )
    }

    fn draw_state(&self, page: &Page, cx: &Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let (title, detail) = page.told();
        let is_starting = page.open.is_none() && !page.has_ended && page.problem.is_none();
        let sign = if is_starting {
            motion::spinner(22., cx)
        } else if page.is_good() {
            icon("check-circle", px(22.)).text_color(colors.success).into_any_element()
        } else if page.problem.is_some() || matches!(page.step, Some(Step::Failed(_))) {
            icon("alert", px(22.)).text_color(colors.danger).into_any_element()
        } else {
            icon("phone", px(22.)).text_color(colors.accent_text).into_any_element()
        };
        let is_over = page.has_ended || page.problem.is_some();
        let again = is_over.then(|| {
            text_button("sharing-page-again", t("sharing.page.again"), false, cx)
                .debug_selector(|| "sharing-page-again".into())
                .on_click(self.press(cx, |this, cx| this.open_page(cx)))
        });
        let close = t(if is_over { "sharing.close" } else { "sharing.page.stop" });
        row(sign, None)
            .id("sharing-page-state")
            .debug_selector(|| "sharing-page-state".into())
            .role(Role::Status)
            .aria_label(format!("{title}. {detail}"))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().font_weight(gpui::FontWeight(600.)).child(title))
                    .when(page.is_moving(), |words| {
                        words.child(div().pt(px(8.)).pb(px(6.)).child(bar(page.part(), 6., cx)))
                    })
                    .child(div().text_size(letters(13., cx)).text_color(colors.muted).child(detail)),
            )
            .children(again)
            .child(
                small_button("sharing-page-close", "close", close)
                    .debug_selector(|| "sharing-page-close".into())
                    .on_click(self.press(cx, |this, cx| this.close_page(cx))),
            )
    }
}

/// Black on white in every theme. Whole pixels for each square, so that no lines show between them.
fn picture(rows: Vec<Vec<bool>>) -> impl IntoElement {
    let paint = move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut gpui::App| {
        let squares = rows.len() + 2 * EDGE;
        let scale = window.scale_factor();
        let side = (f32::from(bounds.size.width) * scale / squares as f32).floor().max(1.) / scale;
        let edge = (f32::from(bounds.size.width) - side * rows.len() as f32) / 2.;
        let edge = (edge * scale).round() / scale;
        for (down, row) in rows.iter().enumerate() {
            for (across, _) in row.iter().enumerate().filter(|(_, is_dark)| **is_dark) {
                let at = bounds.origin + point(px(edge + side * across as f32), px(edge + side * down as f32));
                window.paint_quad(fill(Bounds::new(at, size(px(side), px(side))), rgb(QR[0])));
            }
        }
    };
    div()
        .id("sharing-qr")
        .debug_selector(|| "sharing-qr".into())
        .role(Role::Image)
        .aria_label(t("sharing.page.picture"))
        .size(px(PICTURE))
        .flex_none()
        .rounded(px(12.))
        .overflow_hidden()
        .bg(rgb(QR[1]))
        .child(canvas(|_, _, _| {}, paint).size_full())
}
