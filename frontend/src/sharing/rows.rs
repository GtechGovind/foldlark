//! The lines of the panel: transfers, and devices to send to.

use backend_engine::sharing::{Device, Kind, Step};
use gpui::{AnyElement, Context, FontWeight, IntoElement, Rgba, Role, SharedString, div, prelude::*, px};

use super::{
    Sharing,
    flow::To,
    words,
    work::{State, What, Work},
};
use crate::{
    app::Command,
    transfers::parts::{bar, row, small_button, text},
    ui::{
        controls::{pressable, text_button},
        icons::icon,
        motion,
        text::{t, t_with},
        theme::{colors, letters},
    },
};

impl Sharing {
    pub(super) fn draw_work(&self, work: &Work, cx: &Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let (id, asks) = (work.id, work.state == State::Asking);
        let (title, detail) = words::told(work);
        let is_moving = matches!(work.state, State::Running(Step::Moving { .. }));
        let sign = match &work.state {
            State::Running(Step::Failed(_)) => icon("alert", px(22.)).text_color(colors.danger).into_any_element(),
            State::Running(Step::Done { .. }) => {
                icon("check-circle", px(22.)).text_color(colors.success).into_any_element()
            }
            State::Running(Step::Waiting { .. }) => motion::spinner(22., cx),
            _ => {
                let name = if matches!(work.what, What::Send { .. }) { "share" } else { "download" };
                icon(name, px(22.)).text_color(colors.accent_text).into_any_element()
            }
        };
        let close = t(if work.is_running() { "sharing.cancel" } else { "sharing.close" });
        let close = (!asks).then(|| {
            small_button(("sharing-close", id), "close", format!("{close}: {title}"))
                .debug_selector(|| "sharing-close".into())
                .on_click(self.press(cx, move |this, cx| this.close(id, cx)))
        });
        let words = div()
            .flex_1()
            .min_w_0()
            .child(div().font_weight(FontWeight(600.)).child(title.clone()))
            .when(is_moving, |words| words.child(div().pt(px(8.)).pb(px(6.)).child(bar(work.part(), 6., cx))))
            .when(!detail.is_empty(), |words| {
                words.child(div().text_size(letters(13., cx)).text_color(colors.muted).child(detail.clone()))
            });
        let line = row(sign, asks.then_some(Rgba { a: 0.12, ..colors.accent })).flex_wrap();
        line.id(("sharing-work", id))
            .debug_selector(|| "sharing-work".into())
            .role(if asks { Role::Alert } else { Role::Group })
            .aria_label(format!("{title}. {detail}"))
            .child(words)
            .children(self.draw_actions(work, cx))
            .children(close)
            .children(self.draw_remembering(work, cx))
    }

    /// A line of its own, below the transfer.
    fn draw_remembering(&self, work: &Work, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let (id, about) = (work.id, words::remembering(work)?);
        let button = work.to_remember().map(|_| {
            text_button(("sharing-remember", id), t("sharing.remember"), false, cx)
                .debug_selector(|| "sharing-remember".into())
                .on_click(self.press(cx, move |this, cx| this.remember(id, cx)))
        });
        let about = text(("sharing-remember-why", id), about).flex_1().min_w_0();
        // Below the words, which begin behind the sign.
        let line = div().w_full().pl(px(35.)).pr(px(4.)).flex().items_center().gap(px(13.));
        Some(line.text_size(letters(13., cx)).text_color(colors(cx).muted).child(about).children(button))
    }

    /// Only what can help now.
    fn draw_actions(&self, work: &Work, cx: &Context<Self>) -> Vec<AnyElement> {
        let id = work.id;
        match (&work.state, &work.what) {
            (State::Asking, _) => {
                let no = text_button(("sharing-decline", id), t("sharing.decline"), false, cx)
                    .debug_selector(|| "sharing-decline".into())
                    .on_click(self.press(cx, move |this, cx| this.close(id, cx)));
                let yes = text_button(("sharing-accept", id), t("sharing.accept"), true, cx)
                    .debug_selector(|| "sharing-accept".into())
                    .on_click(self.press(cx, move |this, cx| this.accept(id, cx)));
                vec![no.into_any_element(), yes.into_any_element()]
            }
            (State::Running(Step::Done { first: Some(first), .. }), _) => {
                let first = first.clone();
                let show = text_button(("sharing-show", id), t("sharing.show"), false, cx)
                    .debug_selector(|| "sharing-show".into())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.run(Command::Reveal(first.clone()), window, cx);
                    }));
                vec![show.into_any_element()]
            }
            (State::Running(Step::Failed(_)), What::Send { device, items }) => {
                let (device, items) = (device.clone(), items.clone());
                let again = text_button(("sharing-retry", id), t("sharing.retry"), false, cx)
                    .debug_selector(|| "sharing-retry".into())
                    .on_click(self.press(cx, move |this, cx| {
                        this.items = items.clone();
                        this.close(id, cx);
                        this.send_again(device.clone(), cx);
                    }));
                vec![again.into_any_element()]
            }
            _ => Vec::new(),
        }
    }

    /// Every place to send to. Without files, pressing one asks for them first.
    pub(super) fn draw_devices(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let device = |device: &Device| {
            let detail = match &device.known {
                _ if self.is_sending_to(&device.id) => t("sharing.busy"),
                Some(_) => t("sharing.known"),
                None => "",
            };
            let (icon, name, to) = (words::device_icon(device.kind), words::device_name(device), device.clone());
            self.place(format!("sharing-device-{}", device.id), icon, name, detail, cx)
                .debug_selector(|| "sharing-device".into())
                .on_click(self.press(cx, move |this, cx| this.send(to.clone(), cx)))
        };
        // Windows shows the PCs it finds in its own window, so one line stands for them all.
        let own = self.devices.iter().filter(|device| device.kind != Kind::Windows).map(device);
        let found: Vec<_> = self.devices.iter().filter(|device| device.kind == Kind::Windows).map(device).collect();
        let windows = words::windows_device();
        let windows = self
            .place("sharing-windows".into(), "monitor", windows.name, "", cx)
            .debug_selector(|| "sharing-windows".into())
            .on_click(self.press(cx, |this, cx| this.send_with_windows(cx)));
        let code = self
            .place("sharing-code".into(), "qr", t("sharing.qr").into(), "", cx)
            .debug_selector(|| "sharing-code".into())
            .on_click(self.press(cx, |this, cx| this.open_page(cx)));
        div()
            .id("sharing-devices")
            .role(Role::List)
            .aria_label(t("sharing.nearby"))
            .flex()
            .flex_none()
            .flex_col()
            .children(own)
            .children(found)
            .child(windows)
            .children(self.page.is_none().then_some(code))
    }

    fn place(
        &self,
        id: String,
        sign: &'static str,
        name: String,
        detail: &'static str,
        cx: &Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let colors = colors(cx);
        let mut says = if sign == "qr" { name.clone() } else { t_with("sharing.send_to", &name) };
        if !detail.is_empty() {
            says = format!("{says}, {detail}");
        }
        pressable(SharedString::from(id), says, cx)
            .flex_none()
            .gap(px(13.))
            .px(px(11.))
            .py(px(9.))
            .rounded(px(12.))
            .cursor_pointer()
            .hover(move |place| place.bg(colors.raised))
            .child(icon(sign, px(22.)).text_color(colors.accent_text))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().font_weight(FontWeight(600.)).child(name))
                    .when(!detail.is_empty(), |words| {
                        words.child(div().text_size(letters(13., cx)).text_color(colors.muted).child(detail))
                    }),
            )
    }

    /// What is sent, or how to choose it.
    pub(super) fn draw_items(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let key = if self.items.is_empty() { "sharing.choose" } else { "sharing.choose_others" };
        div().flex().flex_none().justify_end().px(px(12.)).pb(px(8.)).child(
            text_button("sharing-choose", t(key), self.items.is_empty(), cx)
                // The first step gets the whole line.
                .when(self.items.is_empty(), |button| button.flex_1())
                .on_click(self.press(cx, |this, cx| this.choose(To::Later, cx))),
        )
    }
}
