//! The undo history: a list by days where each line can be taken back.

use std::{ops::Range, time::SystemTime};

use backend_core::operations::journal::HistoryEntry;
use backend_engine::operations::{Reply, Task, next_redo, next_undo};
use gpui::{App, Context, FontWeight, IntoElement, Role, Window, div, prelude::*, px, uniform_list};
use gpui_component::{WindowExt, dialog::DialogId};

use super::{
    Transfers,
    confirm::{Step, Weight, ask_yes},
    error,
    parts::{sheet, word},
    words,
};
use crate::{
    app::Backend,
    files::words::clock,
    ui::{
        controls::icon_button,
        icons::icon,
        text::{t, t_with},
        theme::{colors, letters},
    },
};

/// Lines to read. Older ones stay saved.
const LIMIT: usize = 200;
const WIDTH: f32 = 660.;
const TOP: f32 = 130.;
const HEAD: f32 = 66.;
const ROW: f32 = 44.;
/// Below the list.
const FOOT: f32 = 18.;

#[derive(Default)]
pub struct HistoryList {
    /// Newest first.
    entries: Vec<HistoryEntry>,
    lines: Vec<Line>,
    dialog: Option<DialogId>,
    /// Why it could not be read last time.
    problem: Option<&'static str>,
    /// While it is being read.
    pub reader: Option<gpui::Task<()>>,
}

/// A line of the list. The titles are as high as the entries, so only what is on screen is drawn.
enum Line {
    /// Such as "Today".
    Day(String),
    /// Its place in the entries.
    Entry(usize),
}

/// The entries with a title before each day.
fn lines(entries: &[HistoryEntry], now: SystemTime, offset: i64) -> Vec<Line> {
    let mut lines = Vec::with_capacity(entries.len() + 8);
    let mut last = None;
    for (at, entry) in entries.iter().enumerate() {
        let day = words::day(entry.started, now, offset);
        if last.as_ref() != Some(&day) {
            lines.push(Line::Day(day.clone()));
            last = Some(day);
        }
        lines.push(Line::Entry(at));
    }
    lines
}

impl Transfers {
    /// Opens the list, or closes it when it is open.
    pub fn show_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dialog) = self.history.dialog.take() {
            return window.close_dialog_by_id(dialog, cx);
        }
        self.sort_history(cx);
        let this = cx.weak_entity();
        self.history.dialog = Some(window.open_dialog(cx, move |dialog, window, cx| {
            let height = f32::from(window.viewport_size().height) - TOP - HEAD - FOOT - 40.;
            // The window may be closing.
            let Ok(inside) = this.update(cx, |this, cx| this.draw_history(height.max(3. * ROW), cx)) else {
                return dialog;
            };
            let this = this.clone();
            sheet(dialog, WIDTH, 0., t("transfers.history"), inside, cx).margin_top(px(TOP)).on_close(
                move |_, _, cx| {
                    // The window may be closing.
                    let _ = this.update(cx, |this, _| this.history.dialog = None);
                },
            )
        }));
    }

    pub fn can_undo(&self) -> bool {
        next_undo(&self.history.entries).is_some()
    }

    pub fn can_redo(&self) -> bool {
        next_redo(&self.history.entries).is_some()
    }

    /// The newest first.
    pub(super) fn can_be_undone(&self) -> impl Iterator<Item = &HistoryEntry> {
        self.history.entries.iter().filter(|entry| entry.can_undo)
    }

    fn ask_clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let step = Step {
            icon: "warning",
            title: t("transfers.history.clear.ask").into(),
            meaning: t("transfers.history.clear.why").into(),
            yes: t("transfers.history.clear.yes"),
            weight: Weight::ForGood,
        };
        let this = cx.weak_entity();
        let heard = move |reply, _: &mut Window, cx: &mut App| {
            if reply == Reply::Yes {
                // The window may be closing.
                let _ = this.update(cx, |this, cx| this.begin(Task::ForgetHistory, cx));
            }
        };
        ask_yes(step, heard, window, cx);
    }

    /// Reads it again. An older answer still on its way is dropped.
    pub(super) fn read_history(&mut self, cx: &mut Context<Self>) {
        let reading = Backend::engine(cx).operations.history(LIMIT);
        self.history.reader = Some(cx.spawn(async move |this, cx| {
            let answer = match reading {
                Ok(reading) => reading.next().await.unwrap_or(Err("failed")),
                Err(_) => Err("failed"),
            };
            // The window may be closed by now.
            let _ = this.update(cx, |this, cx| {
                this.history.reader = None;
                match answer {
                    Ok(history) => {
                        this.history.entries = history.entries;
                        this.history.problem = None;
                        if this.history.dialog.is_some() {
                            this.sort_history(cx);
                        }
                        if let Some(copy) = history.damaged_copy {
                            this.tell_damaged(&copy, cx);
                        }
                        let can_go_on = history.cut_off.iter().map(Task::count).sum();
                        this.show_cut_off(history.cut_off);
                        if history.unfinished > can_go_on {
                            let others = history.unfinished - can_go_on;
                            this.tell(t_with("transfers.history.unfinished", others), cx);
                        }
                    }
                    Err(code) => {
                        // Said once, not after every job.
                        if this.history.problem.replace(code).is_none() {
                            this.tell(t_with("transfers.history.problem", error(code)), cx);
                        }
                    }
                }
                cx.notify();
            });
        }));
    }

    fn sort_history(&mut self, cx: &App) {
        let offset = Backend::engine(cx).files.clock_offset();
        self.history.lines = lines(&self.history.entries, SystemTime::now(), offset);
    }

    fn draw_history(&self, most: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let close = cx.listener(|this, _, window, cx| this.show_history(window, cx));
        let count = self.history.lines.len();
        let lines = cx.processor(|this, range: Range<usize>, _, cx| {
            let offset = Backend::engine(cx).files.clock_offset();
            let range = range.start..range.end.min(this.history.lines.len());
            range.map(|at| this.draw_line(at, offset, cx).into_any_element()).collect::<Vec<_>>()
        });
        div()
            .id("transfers-history")
            .debug_selector(|| "transfers-history".into())
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(HEAD))
                    .pl(px(26.))
                    .pr(px(14.))
                    .child(
                        div()
                            .flex_1()
                            .text_size(letters(20., cx))
                            .font_weight(FontWeight(680.))
                            .child(t("transfers.history")),
                    )
                    .when(count > 0, |head| {
                        let name = t("transfers.history.clear.yes");
                        head.child(
                            word("transfers-history-clear", t("transfers.history.clear"), name, cx)
                                .debug_selector(|| "transfers-history-clear".into())
                                .on_click(cx.listener(|this, _, window, cx| this.ask_clear(window, cx))),
                        )
                    })
                    .child(
                        icon_button("transfers-history-close", "close", t("transfers.history.close"))
                            .debug_selector(|| "transfers-history-close".into())
                            .on_click(close),
                    ),
            )
            .child(div().px(px(12.)).pb(px(FOOT)).map(|body| {
                if count == 0 {
                    let empty = div().px(px(14.)).pb(px(8.)).text_color(colors.muted);
                    body.child(empty.child(t("transfers.history.empty")))
                } else {
                    let height = (count as f32 * ROW).min(most);
                    body.child(uniform_list("transfers-history-list", count, lines).h(px(height)))
                }
            }))
    }

    fn draw_line(&self, at: usize, offset: i64, cx: &Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let row = div().h(px(ROW)).w_full().px(px(14.)).flex();
        let entry = match &self.history.lines[at] {
            Line::Day(day) => {
                return row
                    .items_end()
                    .pb(px(6.))
                    .text_size(letters(13., cx))
                    .font_weight(FontWeight(640.))
                    .text_color(colors.muted)
                    .child(day.clone())
                    .into_any_element();
            }
            Line::Entry(place) => self.history.entries.get(*place).map(|entry| (*place, entry)),
        };
        let Some((at, entry)) = entry else { return row.into_any_element() };
        let title = words::entry_title(entry);
        let place = words::folder(&entry.example);
        let time = clock(entry.started, offset);
        let (id, undo) = (entry.id, entry.can_undo);
        let action = div().w(px(84.)).flex_none().flex().justify_end().map(|action| {
            if entry.can_undo || entry.can_redo {
                let name = if undo { t("transfers.undo") } else { t("transfers.redo") };
                action.child(
                    word(("transfers-history-action", at), name, format!("{name}: {title}"), cx)
                        .debug_selector(move || format!("transfers-history-action-{at}"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let task = if undo { Task::Undo(Some(id)) } else { Task::Redo(Some(id)) };
                            this.begin(task, cx);
                        })),
                )
            } else {
                action.text_color(colors.muted).child(t("transfers.history.cannot_undo"))
            }
        });
        row.id(("transfers-entry", at))
            .role(Role::ListItem)
            .aria_label(format!("{title}. {place}, {time}"))
            .items_center()
            .gap(px(14.))
            .child(icon(words::entry_icon(entry.kind), px(20.)).text_color(colors.muted))
            .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight(520.)).child(title))
            .child(div().w(px(54.)).flex_none().text_color(colors.muted).child(time))
            .child(action)
            .into_any_element()
    }
}
