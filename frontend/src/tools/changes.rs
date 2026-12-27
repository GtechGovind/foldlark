//! What changed: files and folders that came, went or got another name, the newest first.

use std::{
    ops::Range,
    time::{Duration, SystemTime},
};

use backend_core::navigation::Tool;
use backend_engine::sizes::{Changed, Changes, What};
use gpui::{
    AnyElement, App, Context, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render,
    StatefulInteractiveElement, Styled, Task, Window, div, prelude::FluentBuilder, px, uniform_list,
};

use super::parts::{note, page, waiting};
use crate::{
    app::{Backend, Command, Run},
    files::words::deleted as when,
    ui::{
        controls::{choice, pressable},
        icons::icon,
        text::{number, t, t_with},
        theme::colors,
    },
};

const ROW: f32 = 52.;
const DAY: u64 = 24 * 60 * 60;

/// How far back to look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Back {
    Today,
    Week,
    Month,
    All,
}

const BACK: [(Back, &str); 4] = [
    (Back::Today, "tools.changes.day"),
    (Back::Week, "tools.changes.week"),
    (Back::Month, "tools.changes.month"),
    (Back::All, "tools.changes.all"),
];

enum List {
    Waiting,
    Failed(&'static str),
    Ready(Changes),
}

pub struct ChangesView {
    run: Run,
    back: Back,
    list: List,
    clock_offset: i64,
    /// Dropping it ends the work.
    reading: Task<()>,
}

impl ChangesView {
    pub fn new(run: Run, cx: &mut Context<Self>) -> Self {
        let clock_offset = Backend::engine(cx).files.clock_offset();
        let mut view = Self { run, back: Back::Week, list: List::Waiting, clock_offset, reading: Task::ready(()) };
        view.read(cx);
        view
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let since = since(self.back, SystemTime::now(), self.clock_offset);
        let Ok(changes) = Backend::engine(cx).search.changes(since) else {
            self.list = List::Failed("tools.failed");
            return cx.notify();
        };
        self.reading = cx.spawn(async move |view, cx| {
            while let Some(changes) = changes.next().await {
                let shown = view.update(cx, |view, cx| {
                    view.list = match changes {
                        Ok(changes) => List::Ready(changes),
                        Err(_) => List::Failed("tools.changes.off"),
                    };
                    cx.notify();
                });
                if shown.is_err() {
                    return;
                }
            }
        });
        cx.notify();
    }

    fn choose(&mut self, back: Back, cx: &mut Context<Self>) {
        self.back = back;
        self.read(cx);
    }

    fn rows(&self, rows: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let List::Ready(changes) = &self.list else { return Vec::new() };
        let now = SystemTime::now();
        // The list may be shorter than when it was measured.
        let shown = changes.list.get(rows.start..rows.end.min(changes.list.len())).unwrap_or_default();
        shown.iter().zip(rows).map(|(changed, at)| self.row(at, changed, now, cx)).collect()
    }

    fn row(&self, at: usize, changed: &Changed, now: SystemTime, cx: &mut Context<Self>) -> AnyElement {
        let (colors, note) = (colors(cx), &changed.note);
        let is_gone = note.what == What::Deleted;
        let text = |path: Option<&std::ffi::OsStr>| path.unwrap_or_default().to_string_lossy().into_owned();
        let name = text(changed.path.file_name());
        let folder = changed.path.parent().map(|folder| folder.to_string_lossy().into_owned()).unwrap_or_default();
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(note.when.into());
        let when = if note.unwatched {
            t("tools.changes.unwatched").to_owned()
        } else {
            when(Some(time), now, self.clock_offset)
        };
        let (sign, what) = match note.what {
            What::Added => ("plus", t("tools.changes.added").to_owned()),
            What::Deleted => ("trash", t("tools.changes.deleted").to_owned()),
            What::Renamed => {
                ("edit", t_with("tools.changes.renamed", text(note.old.as_ref().and_then(|old| old.file_name()))))
            }
        };
        let label = t(if is_gone { "tools.changes.gone" } else { "tools.changes.show" });
        let label = label.replacen("{name}", &name, 1).replacen("{what}", &what, 1).replacen("{when}", &when, 1);
        let path = changed.path.clone();
        pressable(("changed", at), label, cx)
            .debug_selector(|| format!("changed-{at}"))
            .w_full()
            .h(px(ROW))
            .px(px(8.))
            .gap(px(12.))
            .rounded(px(10.))
            .child(icon(sign, px(18.)).text_color(colors.muted))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight(500.))
                            .when(is_gone, |name| name.text_color(colors.muted))
                            .child(name),
                    )
                    .child(div().truncate().text_size(px(12.5)).text_color(colors.muted).child(folder)),
            )
            .child(div().max_w(px(220.)).truncate().text_color(colors.muted).child(what))
            .child(div().w(px(180.)).flex_none().truncate().text_right().text_color(colors.muted).child(when))
            // What is gone has no folder to be shown in.
            .when(!is_gone, |row| {
                row.cursor_pointer().hover(move |row| row.bg(colors.selected)).on_click(cx.listener(
                    move |view, _, window, cx| {
                        (view.run.clone())(Command::Reveal(path.clone()), window, cx);
                    },
                ))
            })
            .into_any_element()
    }

    /// The line above the list, and whether there is a list.
    fn state(&self) -> (String, bool) {
        let changes = match &self.list {
            List::Waiting => return (String::new(), false),
            List::Failed(key) => return (t(key).into(), false),
            List::Ready(changes) => changes,
        };
        let Some(since) = changes.since else { return (t("tools.changes.not_read").into(), false) };
        let since = when(Some(since), SystemTime::now(), self.clock_offset);
        let mut line = vec![t_with("tools.changes.known", since)];
        if changes.list.is_empty() {
            line.insert(0, t("tools.changes.none").into());
        } else if changes.has_more {
            line.push(t_with("tools.changes.more", number(changes.list.len())));
        }
        (line.join(". "), !changes.list.is_empty())
    }
}

impl Render for ChangesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.weak_entity();
        let choose = move |back, _: &mut Window, cx: &mut App| {
            // The page may be closed by now.
            let _ = view.update(cx, |view, cx| view.choose(back, cx));
        };
        let back = choice("tools.changes.since", self.back, BACK, choose, cx).into_any_element();
        let page = page(Tool::Changes, vec![back], cx).on_key_down(|event: &KeyDownEvent, window, cx| {
            match event.keystroke.key.as_str() {
                "down" => window.focus_next(cx),
                "up" => window.focus_prev(cx),
                _ => return,
            }
            cx.stop_propagation();
        });
        if matches!(self.list, List::Waiting) {
            return page.child(waiting(cx));
        }
        let (line, has_list) = self.state();
        let List::Ready(changes) = &self.list else { return page.child(note(line, cx)) };
        let rows = cx.processor(|view, rows: Range<usize>, _: &mut Window, cx| view.rows(rows, cx));
        page.child(note(line, cx))
            .when(has_list, |page| page.child(uniform_list("changes", changes.list.len(), rows).flex_1().min_h_0()))
    }
}

/// The first moment of the chosen time, by the user's clock.
fn since(back: Back, now: SystemTime, offset: i64) -> SystemTime {
    let days = match back {
        Back::Today => 0,
        Back::Week => 6,
        Back::Month => 29,
        Back::All => return SystemTime::UNIX_EPOCH,
    };
    let seconds = now.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs();
    let of_day = (seconds as i64 + offset).rem_euclid(DAY as i64) as u64;
    now - Duration::from_secs(of_day + days * DAY)
}

#[cfg(test)]
#[path = "../../tests/unit/tools/changes.rs"]
mod tests;
