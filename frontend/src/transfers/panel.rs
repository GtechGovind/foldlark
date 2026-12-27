//! What runs and what went wrong: a small card for the sidebar, and the panel that it opens.

use std::{ops::Range, rc::Rc, time::SystemTime};

use backend_core::operations::journal::HistoryEntry;
use backend_engine::operations::Task;
use gpui::{
    AnyElement, App, Context, FontWeight, IntoElement, KeyDownEvent, Render, Rgba, Role, Window, div, prelude::*, px,
    uniform_list,
};
use gpui_component::{button::Button, scroll::ScrollableElement};

use super::{
    Panel, Transfers, Work,
    parts::{bar, part, text, word},
    words,
    work::CUT_OFF,
};
use crate::ui::{
    controls::{component_icon, icon_button, pressable, quiet, text_button},
    icons::icon,
    motion,
    text::{t, t_with},
    theme::{colors, shadow, sizes},
};

const WIDTH: f32 = 540.;
/// To the right of the sidebar, and above the lower edge of the window.
const LEFT: f32 = 24.;
const BOTTOM: f32 = 26.;
/// The card of a small window, beside the narrow sidebar.
const SMALL_LEFT: f32 = 64.;
const CARD: f32 = 210.;
/// Failed items shown at once. The others are reached by scrolling.
const FAILURES: usize = 4;
const FAILURE_HEIGHT: f32 = 24.;
/// Finished work below what runs.
const DONE: usize = 2;

impl Render for Transfers {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.panel == Panel::Closed {
            return div();
        }
        let colors = colors(cx);
        let room = window.viewport_size();
        let left = px(sizes(cx).sidebar + LEFT).min(room.width - px(WIDTH + 16.)).max(px(16.));
        let works: Vec<_> =
            self.works.iter().filter(|work| work.is_visible()).map(|work| self.draw_work(work, cx)).collect();
        let notices: Vec<_> = (0..self.notices.len()).map(|at| self.draw_notice(at, cx)).collect();
        let now = SystemTime::now();
        let done: Vec<_> =
            self.can_be_undone().take(DONE).enumerate().map(|(at, entry)| self.draw_done(at, entry, now, cx)).collect();
        let is_empty = works.is_empty() && notices.is_empty();
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(46.))
            .pl(px(12.))
            .pr(px(4.))
            .child(div().flex_1().text_size(px(17.)).font_weight(FontWeight(660.)).child(t("transfers.work")))
            .child(
                word("transfers-show-history", t("transfers.history"), t("transfers.history"), cx)
                    .on_click(cx.listener(|this, _, window, cx| this.show_history(window, cx))),
            )
            .child(
                icon_button("transfers-hide", "close", t("transfers.hide"))
                    .size(px(34.))
                    .debug_selector(|| "transfers-hide".into())
                    .on_click(cx.listener(|this, _, _, cx| this.show_panel(Panel::Closed, cx))),
            );
        let rows = div()
            .flex()
            .flex_col()
            .children(works)
            .children(notices)
            .when(is_empty, |rows| {
                let nothing = text("transfers-nothing", t("transfers.nothing_runs"));
                rows.child(nothing.px(px(12.)).py(px(11.)).text_color(colors.muted))
            })
            .when(!done.is_empty(), |rows| {
                rows.child(div().h(px(1.)).flex_none().mx(px(12.)).my(px(6.)).bg(colors.line))
            })
            .children(done);
        let sheet = div()
            .id("transfers-panel")
            .debug_selector(|| "transfers-panel".into())
            .role(Role::Region)
            .aria_label(t("transfers.work"))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    this.show_panel(Panel::Closed, cx);
                    cx.stop_propagation();
                }
            }))
            // Clicks must not reach the files below.
            .occlude()
            .relative()
            .w_full()
            .max_h((room.height - px(BOTTOM + 60.)).max(px(120.)))
            .flex()
            .flex_col()
            .p(px(8.))
            .rounded(px(16.))
            .bg(colors.panel)
            .shadow(shadow(true, cx))
            .text_color(colors.text)
            .text_size(px(sizes(cx).text))
            .child(head)
            .child(div().flex_1().min_h_0().child(rows).overflow_y_scrollbar());
        div().absolute().left(left).bottom(px(BOTTOM)).w(px(WIDTH).min(room.width - px(32.))).child(motion::appear(
            sheet,
            "transfers-panel-in",
            cx,
        ))
    }
}

impl Transfers {
    /// The small card for the sidebar. `None` when nothing runs and nothing has to be told.
    pub fn card(&self, cx: &App) -> Option<AnyElement> {
        let running: Vec<_> = self.works.iter().filter(|work| work.job.is_some() && work.shown).collect();
        let has_news = !self.notices.is_empty() || self.works.iter().any(|work| work.job.is_none());
        let asks = self.works.iter().any(Work::has_hidden_question);
        let title = match running.as_slice() {
            _ if asks => t("transfers.card.asks").into(),
            [] if has_news => t("transfers.card.news").into(),
            [] => return None,
            [one] => words::short_title(&one.task),
            many => t_with("transfers.card.many", many.len()),
        };
        let part = running.iter().map(|work| part(&work.progress)).sum::<f32>() / running.len().max(1) as f32;
        let percent = (!running.is_empty()).then(|| t_with("transfers.percent", (part * 100.) as u32));
        let colors = colors(cx);
        let this = self.this.clone();
        let label = [Some(title.clone()), percent.clone()].into_iter().flatten().collect::<Vec<_>>().join(", ");
        let card = pressable("transfers-card", label, cx)
            .debug_selector(|| "transfers-card".into())
            .aria_expanded(self.panel != Panel::Closed)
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
                    .children(percent.map(|percent| div().text_color(colors.muted).child(percent))),
            )
            .when(!running.is_empty(), |card| card.child(div().pt(px(9.)).child(bar(part, 5., cx))))
            .on_click(move |_, _, cx| {
                // The window may be closing.
                let _ = this.update(cx, |this, cx| {
                    this.show_panel(if this.panel == Panel::Closed { Panel::Asked } else { Panel::Closed }, cx);
                });
            });
        Some(card.into_any_element())
    }

    /// The card for a small window, where the sidebar is too narrow for it.
    pub fn floating_card(&self, cx: &App) -> Option<AnyElement> {
        // The panel says the same.
        let card = self.card(cx).filter(|_| self.panel == Panel::Closed)?;
        let floating = div().absolute().left(px(SMALL_LEFT)).bottom(px(BOTTOM)).w(px(CARD));
        let sheet = div().occlude().rounded(px(12.)).bg(colors(cx).panel).shadow(shadow(true, cx)).child(card);
        Some(floating.child(sheet).into_any_element())
    }

    fn draw_notice(&self, at: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let close = cx.listener(move |this, _, _, cx| {
            if at < this.notices.len() {
                this.notices.remove(at);
            }
            this.close_empty_panel();
            cx.notify();
        });
        let notice = self.notices[at].clone();
        row(icon("alert", px(22.)).text_color(colors(cx).accent_text), None)
            .id(("transfers-notice", at))
            .role(Role::Status)
            .aria_label(notice.clone())
            .child(div().flex_1().min_w_0().child(notice))
            .child(small_button(("transfers-notice-close", at), "close", t("transfers.close")).on_click(close))
    }

    fn draw_work(&self, work: &Work, cx: &Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let (id, runs) = (work.id, work.job.is_some());
        let failed = !work.failures.is_empty() || work.summary.problem.is_some();
        let (title, detail) = words::told(work);
        let close_name = if runs { "transfers.cancel" } else { "transfers.close" };
        let close = small_button(("transfers-close", id), "close", format!("{}: {title}", t(close_name)))
            .debug_selector(|| "transfers-close".into())
            .on_click(cx.listener(move |this, _, window, cx| this.close(id, window, cx)));
        let sign = match (runs, failed) {
            (true, _) => icon(words::task_icon(&work.task), px(22.)).text_color(colors.accent_text),
            (_, true) => icon("alert", px(22.)).text_color(colors.danger),
            _ => icon("check-circle", px(22.)).text_color(colors.success),
        };
        let speed = (runs && !work.paused && work.progress.speed > 0).then(|| words::speed(work.progress.speed));
        let heard = [Some(format!("{title}. {detail}")), speed.clone()].into_iter().flatten().collect::<Vec<_>>();
        row(sign, (!runs && failed).then_some(Rgba { a: 0.12, ..colors.danger }))
            .id(("transfers-work", id))
            .debug_selector(|| "transfers-work".into())
            .role(Role::Group)
            .aria_label(heard.join(", "))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().font_weight(FontWeight(600.)).child(title.clone()))
                    .when(runs, |words| {
                        words.child(div().pt(px(8.)).pb(px(6.)).child(bar(part(&work.progress), 6., cx)))
                    })
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .text_size(px(13.))
                            .text_color(colors.muted)
                            .child(div().flex_1().min_w_0().child(detail))
                            .children(speed),
                    )
                    .when(work.failures.len() > 1, |words| words.child(self.draw_failures(work, cx)))
                    .children(self.draw_holders(work, cx)),
            )
            .children(self.draw_actions(work, cx))
            .children(self.draw_queue(work, &title, cx))
            .child(close)
    }

    /// Only what can help. Trying again is known once the work has ended.
    fn draw_actions(&self, work: &Work, cx: &Context<Self>) -> Vec<Button> {
        let id = work.id;
        let button = |name: &'static str, label: &'static str, task: &Rc<Task>| {
            let task = task.clone();
            text_button((name, id), t(label), false, cx)
                .debug_selector(move || name.into())
                .on_click(cx.listener(move |this, _, _, cx| this.instead(id, (*task).clone(), cx)))
        };
        let retry = if work.summary.problem == Some(CUT_OFF) { "transfers.go_on" } else { "transfers.retry" };
        let again = |task| button("transfers-retry", retry, task).icon(component_icon("refresh"));
        let for_good = |task| button("transfers-for-good", "transfers.delete_for_good", task);
        let answer = work.has_hidden_question().then(|| {
            text_button(("transfers-answer", id), t("transfers.answer"), true, cx)
                .debug_selector(|| "transfers-answer".into())
                .on_click(cx.listener(move |this, _, window, cx| this.show_conflict(id, window, cx)))
        });
        let ways = work.again.iter().map(again).chain(work.for_good.iter().map(for_good));
        answer.into_iter().chain(ways).collect()
    }

    fn draw_failures(&self, work: &Work, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (id, count) = (work.id, work.failures.len());
        let lines = cx.processor(move |this, range: Range<usize>, _, _| {
            let failures = this.work(id).and_then(|work| work.failures.get(range.clone())).unwrap_or_default();
            let line = |(at, failure)| {
                let line = text(("transfers-failure", at), words::failure(failure)).role(Role::ListItem);
                line.h(px(FAILURE_HEIGHT)).line_height(px(FAILURE_HEIGHT)).truncate()
            };
            range.zip(failures).map(line).collect::<Vec<_>>()
        });
        div()
            .id(("transfers-failures", id))
            .debug_selector(|| "transfers-failures".into())
            .role(Role::List)
            .aria_label(t("transfers.failures"))
            .text_size(px(13.))
            .h(px(FAILURE_HEIGHT * count.min(FAILURES) as f32))
            .child(uniform_list(("transfers-failure-list", id), count, lines).size_full())
    }

    fn draw_done(
        &self,
        at: usize,
        entry: &HistoryEntry,
        now: SystemTime,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let (title, when) = (words::entry_title(entry), words::ago(entry.started, now));
        let id = entry.id;
        let undo = text_button("transfers-done-undo", t("transfers.undo"), false, cx)
            .icon(component_icon("undo"))
            .accessibility_label(format!("{}: {title}", t("transfers.undo")))
            .on_click(cx.listener(move |this, _, _, cx| this.begin(Task::Undo(Some(id)), cx)));
        row(icon("check-circle", px(22.)).text_color(colors.success), None)
            .id(("transfers-done", at))
            .role(Role::Group)
            .aria_label(format!("{title}. {when}"))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().font_weight(FontWeight(600.)).child(title))
                    .child(div().text_size(px(13.)).text_color(colors.muted).child(when)),
            )
            .child(undo)
    }
}

fn row(sign: impl IntoElement, behind: Option<Rgba>) -> gpui::Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(13.))
        .py(px(11.))
        .pl(px(12.))
        .pr(px(8.))
        .rounded(px(12.))
        .when_some(behind, |row, color| row.bg(color))
        .child(sign)
}

pub(super) fn small_button(id: impl Into<gpui::ElementId>, icon: &str, label: impl Into<gpui::SharedString>) -> Button {
    icon_button(id, icon, label).size(px(34.)).flex_none()
}
