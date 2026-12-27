//! The panel: what runs or went wrong, then the open questions.

use std::{ops::Range, rc::Rc};

use backend_engine::operations::Task;
use gpui::{
    Context, Div, ElementId, FontWeight, IntoElement, Render, Role, SharedString, Stateful, Window, div, prelude::*,
    px, uniform_list,
};
use gpui_component::{
    Icon, Sizable,
    button::{Button, ButtonVariants},
    progress::Progress,
    scroll::ScrollableElement,
};

use super::{Transfers, Work, words};
use crate::ui::{
    text::t,
    theme::{MONO, colors},
};

/// Failed items shown at once. The others are reached by scrolling.
const FAILURES: usize = 4;
const FAILURE_HEIGHT: f32 = 28.;

pub fn icon_button(id: impl Into<ElementId>, icon: &'static str, name: impl Into<SharedString>) -> Button {
    let name = name.into();
    let icon = Icon::empty().path(format!("icons/{icon}.svg"));
    Button::new(id).ghost().icon(icon).with_size(px(32.)).tooltip(name.clone()).accessibility_label(name)
}

/// Text that a screen reader can stop at.
pub fn text(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Stateful<Div> {
    let text = text.into();
    div().id(id).role(Role::Label).aria_label(text.clone()).child(text)
}

impl Render for Transfers {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let has_rows = self.works.iter().any(|work| work.is_visible() || work.conflict.is_some());
        if !has_rows && self.notices.is_empty() && !self.history_is_open() {
            return div();
        }
        let colors = colors(cx);
        let conflicts = self.works.iter().filter_map(|work| Some((work.id, work.conflict.as_ref()?)));
        let conflicts: Vec<_> = conflicts.map(|(id, asked)| self.draw_conflict(id, asked, cx)).collect();
        let works: Vec<_> =
            self.works.iter().filter(|work| work.is_visible()).map(|work| self.draw_work(work, cx)).collect();
        let notices: Vec<_> = (0..self.notices.len()).map(|at| self.draw_notice(at, cx)).collect();
        let rows = div()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .children(notices)
            .children(works)
            .children(conflicts)
            .when(!has_rows, |rows| {
                rows.child(text("transfers-nothing", t("transfers.nothing_runs")).text_color(colors.muted))
            });
        div().child(
            div()
                .debug_selector(|| "transfers-panel".into())
                .flex()
                .w_full()
                .border_t_1()
                .border_color(colors.line)
                .bg(colors.background)
                .text_color(colors.text)
                .text_size(px(14.))
                .child(div().flex_1().min_w_0().max_h(px(420.)).child(rows).overflow_y_scrollbar())
                .when(self.history_is_open(), |panel| panel.child(self.draw_history(cx))),
        )
    }
}

impl Transfers {
    fn draw_notice(&self, at: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let close = cx.listener(move |this, _, _, cx| {
            if at < this.notices.len() {
                this.notices.remove(at);
            }
            cx.notify();
        });
        div()
            .id(("transfers-notice", at))
            .role(Role::Status)
            .aria_label(self.notices[at].clone())
            .flex()
            .items_center()
            .gap(px(10.))
            .child(div().flex_1().min_w_0().child(self.notices[at].clone()))
            .child(icon_button(("transfers-notice-close", at), "close", t("transfers.close")).on_click(close))
    }

    fn draw_work(&self, work: &Work, cx: &Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let id = work.id;
        let runs = work.job.is_some();
        let title = words::task_title(&work.task);
        let detail = words::detail(work);
        let close_name = if runs { "transfers.cancel" } else { "transfers.close" };
        let close = icon_button(("transfers-close", id), "close", format!("{}: {title}", t(close_name)))
            .debug_selector(|| "transfers-close".into())
            .on_click(cx.listener(move |this, _, _, cx| this.close(id, cx)));
        let head = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().font_weight(FontWeight::MEDIUM).child(title.clone()))
                    .child(div().text_size(px(13.)).text_color(colors.muted).child(detail.clone())),
            )
            .when(runs && work.progress.speed > 0, |head| {
                let speed = words::fill("transfers.speed", &[&words::size(work.progress.speed)]);
                head.child(
                    text(("transfers-speed", id), speed).font_family(MONO).text_size(px(12.5)).text_color(colors.muted),
                )
            })
            .children(self.draw_actions(work, cx))
            .child(close);
        div()
            .id(("transfers-work", id))
            .debug_selector(|| "transfers-work".into())
            .role(Role::Group)
            .aria_label(format!("{title}. {detail}"))
            .pb(px(12.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .border_b_1()
            .border_color(colors.line)
            .child(head)
            .when(runs, |row| {
                row.child(
                    Progress::new(("transfers-progress", id))
                        .h(px(7.))
                        .color(colors.accent)
                        .value(work.percent())
                        .accessibility_label(title),
                )
            })
            .when(!work.failures.is_empty(), |row| row.child(self.draw_failures(work, cx)))
    }

    /// Only what can help. Both are known once the work has ended.
    fn draw_actions(&self, work: &Work, cx: &Context<Self>) -> Vec<Button> {
        let id = work.id;
        let button = |name: &'static str, label: &'static str, task: &Rc<Task>| {
            let task = task.clone();
            Button::new((name, id))
                .outline()
                .h(px(32.))
                .label(t(label))
                .debug_selector(move || name.into())
                .on_click(cx.listener(move |this, _, window, cx| this.instead(id, (*task).clone(), window, cx)))
        };
        let retry = work.again.iter().map(|task| button("transfers-retry", "transfers.retry", task));
        let for_good = work.for_good.iter().map(|task| button("transfers-for-good", "transfers.delete_for_good", task));
        retry.chain(for_good).collect()
    }

    fn draw_failures(&self, work: &Work, cx: &Context<Self>) -> impl IntoElement + use<> {
        let danger = colors(cx).danger;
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
            .text_color(danger)
            .h(px(FAILURE_HEIGHT * count.min(FAILURES) as f32))
            .child(uniform_list(("transfers-failure-list", id), count, lines).size_full())
    }
}

impl Work {
    fn percent(&self) -> f32 {
        let now = &self.progress;
        let (done, total) =
            if now.bytes_total > 0 { (now.bytes_done, now.bytes_total) } else { (now.items_done, now.items_total) };
        if total == 0 { 0. } else { (done as f64 / total as f64 * 100.) as f32 }
    }
}
