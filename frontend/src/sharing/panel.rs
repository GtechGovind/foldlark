//! The panel, and the small card for the sidebar that opens it.

use backend_engine::sharing::Receiving;
use gpui::{
    AnyElement, App, ClickEvent, Context, FontWeight, IntoElement, KeyDownEvent, Render, Role, Window, div, prelude::*,
    px,
};
use gpui_component::scroll::ScrollableElement;

use super::{Sharing, State, flow::receive_always, words};
use crate::{
    app::{Backend, Command},
    transfers::parts::{bar, text, word},
    ui::{
        controls::{icon_button, pressable, quiet, switch},
        icons::icon,
        motion,
        text::{t, t_with},
        theme::{colors, letters, shadow, sizes},
    },
};

const WIDTH: f32 = 460.;
const EDGE: f32 = 26.;
/// Below the tabs and the buttons of the window.
const TOP: f32 = 60.;
const WINDOWS_PAGE: &str = "ms-settings:crossdevice";

impl Render for Sharing {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.shown_in != Some(window.window_handle()) {
            return div();
        }
        let colors = colors(cx);
        let room = window.viewport_size();
        let title = if self.items.is_empty() {
            t("sharing.title").into()
        } else {
            t_with("sharing.title.items", words::items(&self.items))
        };
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(46.))
            .pl(px(12.))
            .pr(px(4.))
            .child(
                text("sharing-title", title)
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(letters(17., cx))
                    .font_weight(FontWeight(660.)),
            )
            .child(
                icon_button("sharing-hide", "close", t("sharing.hide"))
                    .size(px(34.))
                    .debug_selector(|| "sharing-hide".into())
                    .on_click(cx.listener(|this, _, _, cx| this.hide(cx))),
            );
        // What needs an answer is always in sight.
        let (asking, others): (Vec<_>, Vec<_>) = self.works.iter().partition(|work| work.state == State::Asking);
        let works: Vec<_> = asking.into_iter().chain(others).map(|work| self.draw_work(work, cx)).collect();
        let inside = div()
            .flex()
            .flex_col()
            .children(works)
            .children(self.page.as_ref().map(|page| self.draw_page(page, cx)))
            .child(self.draw_items(cx))
            .child(self.draw_looking(cx))
            .child(self.draw_devices(cx))
            .child(div().h(px(1.)).flex_none().mx(px(12.)).my(px(8.)).bg(colors.line))
            .child(self.draw_receiving(cx));
        let sheet = div()
            .id("sharing-panel")
            .debug_selector(|| "sharing-panel".into())
            .track_focus(&self.focus)
            .role(Role::Region)
            .aria_label(t("sharing.title"))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    this.hide(cx);
                    cx.stop_propagation();
                }
            }))
            // Clicks must not reach the files below.
            .occlude()
            .relative()
            .w_full()
            .max_h((room.height - px(EDGE + TOP)).max(px(120.)))
            .flex()
            .flex_col()
            .p(px(8.))
            .rounded(px(16.))
            .bg(colors.panel)
            .shadow(shadow(true, cx))
            .text_color(colors.text)
            .text_size(px(sizes(cx).text))
            .child(head)
            .child(div().flex_1().min_h_0().child(inside).overflow_y_scrollbar());
        let sheet = motion::appear(sheet, "sharing-panel-in", cx);
        // It hangs from the top and grows downwards. So "Accept" stays below the mouse when a device or a line comes later.
        div().absolute().right(px(EDGE)).top(px(TOP)).w(px(WIDTH).min(room.width - px(2. * EDGE))).child(sheet)
    }
}

impl Sharing {
    /// The small card for the sidebar. `None` when nothing runs and nothing has to be told.
    pub fn card(&self, cx: &App) -> Option<AnyElement> {
        if self.shown_in.is_some() {
            return None;
        }
        let mut parts: Vec<_> =
            self.works.iter().map(|work| (words::told(work).0, work.is_running(), work.part())).collect();
        if let Some(page) = &self.page {
            parts.push((page.told().0, page.is_moving(), page.part()));
        }
        // What runs is worth more than what has ended.
        let running: Vec<_> = parts.iter().filter(|(_, is_running, _)| *is_running).collect();
        let title = match (running.as_slice(), parts.last()) {
            ([one], _) => one.0.clone(),
            ([], last) => last?.0.clone(),
            (many, _) => t_with("sharing.card.many", many.len()),
        };
        let part = running.iter().map(|(.., part)| part).sum::<f32>() / running.len().max(1) as f32;
        let percent = (!running.is_empty()).then(|| t_with("sharing.percent", (part * 100.) as u32));
        let label = [Some(title.clone()), percent.clone()].into_iter().flatten().collect::<Vec<_>>().join(", ");
        let card = pressable("sharing-card", label, cx)
            .debug_selector(|| "sharing-card".into())
            .w_full()
            .flex_none()
            .flex_col()
            .items_stretch()
            .px(px(12.))
            .py(px(11.))
            .rounded(px(12.))
            .cursor_pointer()
            .bg(quiet(cx))
            .text_size(px(sizes(cx).text - 1.))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight(600.)).child(title))
                    .children(percent.map(|percent| div().text_color(colors(cx).muted).child(percent))),
            )
            .when(!running.is_empty(), |card| card.child(div().pt(px(9.)).child(bar(part, 5., cx))))
            .on_click(|_, window, cx| super::share(Vec::new(), window, cx));
        Some(card.into_any_element())
    }

    /// For a button that may be gone afterwards. The keyboard then stays in the panel.
    pub(super) fn press<F: Fn(&mut Self, &mut Context<Self>) + 'static>(
        &self,
        cx: &Context<Self>,
        work: F,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<F> {
        let this = cx.weak_entity();
        move |_, window, cx| {
            // The app may be ending.
            let _ = this.update(cx, |this, cx| {
                this.focus.focus(window, cx);
                work(this, cx);
            });
        }
    }

    pub(super) fn run(&self, command: Command, window: &mut Window, cx: &mut App) {
        let here = window.window_handle();
        if let Some((_, run)) = self.windows.iter().find(|(window, _)| *window == here) {
            run(command, window, cx);
        }
    }

    /// Whether devices are being looked for, and what is in the way.
    fn draw_looking(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let muted = colors(cx).muted;
        let around = self.around.as_ref();
        let has_ended = around.is_some_and(|around| around.ended);
        let is_looking = around.is_some_and(|around| around.search) && !has_ended;
        let limits: Vec<_> = self
            .limits
            .iter()
            .enumerate()
            .map(|(at, code)| {
                let line = words::problem(code);
                div()
                    .id(("sharing-limit", at))
                    .debug_selector(|| "sharing-limit".into())
                    .role(Role::Status)
                    .aria_label(line)
                    .flex()
                    .gap(px(10.))
                    .px(px(12.))
                    .py(px(6.))
                    .child(icon("alert", px(18.)).text_color(colors(cx).danger))
                    .child(div().flex_1().min_w_0().text_size(letters(13., cx)).child(line))
            })
            .collect();
        let looking = (is_looking && self.devices.is_empty()).then(|| {
            div().flex().gap(px(13.)).px(px(12.)).py(px(8.)).child(motion::spinner(22., cx)).child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(text("sharing-looking", t("sharing.looking")).font_weight(FontWeight(600.)))
                    .child(
                        text("sharing-looking-why", t("sharing.looking.why"))
                            .text_size(letters(13., cx))
                            .text_color(muted),
                    ),
            )
        });
        let later = (!is_looking && !has_ended)
            .then(|| text("sharing-later", t("sharing.later")).px(px(12.)).py(px(8.)).text_color(muted));
        let again = has_ended.then(|| {
            div().flex().px(px(4.)).child(
                word("sharing-look-again", t("sharing.look_again"), t("sharing.look_again"), cx)
                    .debug_selector(|| "sharing-look-again".into())
                    .on_click(self.press(cx, |this, cx| this.look_again(cx))),
            )
        });
        div().flex().flex_none().flex_col().children(limits).children(looking).children(later).children(again)
    }

    /// What this PC takes from others.
    fn draw_receiving(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let muted = colors(cx).muted;
        let is_on = Backend::engine(cx).settings.read(|settings| settings.receive_nearby);
        let own = self.windows_receiving.map(|state| {
            let line = t(match state {
                Receiving::Off => "sharing.windows_receiving.off",
                Receiving::OwnDevices => "sharing.windows_receiving.own",
                Receiving::Everyone => "sharing.windows_receiving.everyone",
            });
            div().flex().items_center().gap(px(8.)).child(text("sharing-windows-state", line).flex_1().min_w_0()).child(
                word("sharing-windows-settings", t("sharing.windows_settings"), t("sharing.windows_settings"), cx)
                    .on_click(
                        cx.listener(|this, _, window, cx| {
                            this.run(Command::OpenSettingsPage(WINDOWS_PAGE), window, cx)
                        }),
                    ),
            )
        });
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(6.))
            .px(px(12.))
            .pb(px(8.))
            .text_size(letters(13., cx))
            .text_color(muted)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(sizes(cx).text))
                            .text_color(colors(cx).text)
                            .font_weight(FontWeight(600.))
                            .child(t("sharing.receive")),
                    )
                    .child(switch("sharing.receive", is_on, |is_on, _, cx| receive_always(is_on, cx), cx)),
            )
            .child(text("sharing-receive-why", t("sharing.receive.why")))
            .children(own)
    }
}
