//! The undo history: a list where each line can be taken back.

use std::time::SystemTime;

use backend_core::operations::journal::HistoryEntry;
use backend_engine::operations::{Task, next_redo, next_undo};
use gpui::{Context, IntoElement, Role, Window, div, prelude::*, px, uniform_list};
use gpui_component::button::Button;

use super::{Transfers, draw::icon_button, words};
use crate::{
    app::Backend,
    ui::{
        text::{t, t_with},
        theme::colors,
    },
};

/// Lines to read. Older ones stay saved.
const LIMIT: usize = 200;

#[derive(Default)]
pub struct HistoryList {
    /// Newest first.
    entries: Vec<HistoryEntry>,
    open: bool,
    /// Why it could not be read last time.
    problem: Option<&'static str>,
    reader: Option<gpui::Task<()>>,
}

impl Transfers {
    pub fn show_history(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.history.open = !self.history.open;
        cx.notify();
    }

    pub fn can_undo(&self) -> bool {
        next_undo(&self.history.entries).is_some()
    }

    pub fn can_redo(&self) -> bool {
        next_redo(&self.history.entries).is_some()
    }

    pub(super) fn history_is_open(&self) -> bool {
        self.history.open
    }

    /// Reads it again. An older answer still on its way is dropped.
    pub(super) fn read_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let reading = Backend::engine(cx).operations.history(LIMIT);
        self.history.reader = Some(cx.spawn_in(window, async move |this, cx| {
            let answer = match reading {
                Ok(reading) => reading.next().await.unwrap_or(Err("failed")),
                Err(_) => Err("failed"),
            };
            // The window may be closed by now.
            let _ = this.update(cx, |this, cx| {
                match answer {
                    Ok(history) => {
                        this.history.entries = history.entries;
                        this.history.problem = None;
                        if let Some(copy) = history.damaged_copy {
                            this.tell_damaged(&copy);
                        }
                        if history.unfinished > 0 {
                            this.notices.push(t_with("transfers.history.unfinished", history.unfinished).into());
                        }
                    }
                    Err(code) => {
                        // Said once, not after every job.
                        if this.history.problem.replace(code).is_none() {
                            this.notices.push(t_with("transfers.history.problem", words::error(code)).into());
                        }
                    }
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn draw_history(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let close = cx.listener(|this, _, window, cx| this.show_history(window, cx));
        let count = self.history.entries.len();
        let lines = cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
            range.filter_map(|at| Some(this.draw_entry(at, this.history.entries.get(at)?, cx))).collect::<Vec<_>>()
        });
        div()
            .id("transfers-history")
            .debug_selector(|| "transfers-history".into())
            .role(Role::Region)
            .aria_label(t("transfers.history"))
            .flex_none()
            .w(px(380.))
            .h(px(360.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .border_l_1()
            .border_color(colors.line)
            .px(px(22.))
            .py(px(16.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(div().flex_1().text_size(px(18.)).child(t("transfers.history")))
                    .child(
                        icon_button("transfers-history-close", "close", t("transfers.history.close")).on_click(close),
                    ),
            )
            .map(|aside| {
                if count == 0 {
                    aside.child(div().flex_1().text_color(colors.muted).child(t("transfers.history.empty")))
                } else {
                    aside.child(uniform_list("transfers-history-list", count, lines).flex_1().min_h_0())
                }
            })
            .child(div().text_size(px(13.)).text_color(colors.muted).child(t("transfers.history.stays")))
    }

    fn draw_entry(&self, at: usize, entry: &HistoryEntry, cx: &Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let title = words::entry_title(entry);
        let (id, undo) = (entry.id, entry.can_undo);
        let action = if undo { t("transfers.undo") } else { t("transfers.redo") };
        let button = Button::new(("transfers-history-action", at))
            .outline()
            .h(px(32.))
            .label(action)
            .accessibility_label(format!("{action}: {title}"))
            .debug_selector(move || format!("transfers-history-action-{at}"))
            .on_click(cx.listener(move |this, _, window, cx| {
                let task = if undo { Task::Undo(Some(id)) } else { Task::Redo(Some(id)) };
                this.begin(task, window, cx);
            }));
        let place = words::entry_place(entry, SystemTime::now());
        div()
            .id(("transfers-entry", at))
            .role(Role::ListItem)
            .aria_label(format!("{title}. {place}"))
            .h(px(62.))
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.))
            .border_b_1()
            .border_color(colors.line)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(title))
                    .child(div().truncate().text_size(px(13.)).text_color(colors.muted).child(place)),
            )
            .map(|line| {
                if entry.can_undo || entry.can_redo {
                    line.child(button)
                } else {
                    let text = t("transfers.history.cannot_undo");
                    line.child(div().text_size(px(13.)).text_color(colors.muted).child(text))
                }
            })
    }
}
