//! What changed: files and folders that came, went or got another name, the newest first.

use std::{
    ops::Range,
    time::{Duration, SystemTime},
};

use backend_core::navigation::Tool;
use backend_engine::sizes::{Changed, Changes, What};
use gpui::{
    AnyElement, App, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Task, Window, div, prelude::FluentBuilder, px, relative, uniform_list,
};

use super::page::{INSIDE, arrows, message, note, page, pick, to_settings, waiting, worded};
use crate::{
    app::{Backend, Command, Run},
    files::words::deleted as when,
    ui::{
        controls::pressable,
        icons::icon,
        text::{number, t, t_with},
        theme::{colors, letters},
        touch,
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
    /// Without a split view. The pane says it when it draws the page.
    pub(super) is_alone: bool,
    back: Back,
    list: List,
    clock_offset: i64,
    /// Dropping it ends the work.
    reading: Task<()>,
}

impl ChangesView {
    pub fn new(run: Run, cx: &mut Context<Self>) -> Self {
        let clock_offset = Backend::engine(cx).files.clock_offset();
        let mut view =
            Self { run, is_alone: true, back: Back::Week, list: List::Waiting, clock_offset, reading: Task::ready(()) };
        view.read(cx);
        view
    }

    /// Also for F5.
    pub(super) fn read(&mut self, cx: &mut Context<Self>) {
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
            .h(px(touch::target(letters(ROW, cx).into())))
            .px(px(INSIDE - 1.))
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
                    .child(
                        div()
                            .truncate()
                            .text_ellipsis_start()
                            .text_size(letters(12.5, cx))
                            .text_color(colors.muted)
                            .child(folder),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .max_w(relative(0.45))
                    .text_right()
                    .text_color(colors.muted)
                    .child(div().truncate().child(what))
                    .child(div().truncate().text_size(letters(12.5, cx)).child(when)),
            )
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

    /// Why there is no list or that it is not all, and since when changes are known.
    fn state(&self) -> (Option<String>, Option<String>) {
        let changes = match &self.list {
            List::Waiting => return (None, None),
            List::Failed(key) => return (Some(t(key).into()), None),
            List::Ready(changes) => changes,
        };
        let Some(since) = changes.since else { return (Some(t("tools.changes.not_read").into()), None) };
        let known = t_with("tools.changes.known", when(Some(since), SystemTime::now(), self.clock_offset));
        let says = if changes.list.is_empty() {
            Some(t("tools.changes.none").into())
        } else {
            changes.has_more.then(|| t_with("tools.changes.more", number(changes.list.len())))
        };
        (says, Some(known))
    }
}

impl Render for ChangesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.weak_entity();
        let choose = move |back, _: &mut Window, cx: &mut App| {
            // The page may be closed by now.
            let _ = view.update(cx, |view, cx| view.choose(back, cx));
        };
        let back = pick(self.is_alone, "tools.changes.since", self.back, worded(&BACK), choose, &self.run, cx);
        let page = arrows(page(&Tool::Changes, self.is_alone, vec![back], cx));
        if matches!(self.list, List::Waiting) {
            return page.child(waiting("tools.changes.looking", cx));
        }
        let (says, known) = self.state();
        match &self.list {
            List::Ready(changes) if !changes.list.is_empty() => {
                let rows = cx.processor(|view, rows: Range<usize>, _: &mut Window, cx| view.rows(rows, cx));
                let line = known.into_iter().chain(says).collect::<Vec<_>>().join(". ");
                page.child(note(line, cx))
                    .child(uniform_list("changes", changes.list.len(), rows).flex_1().min_h(letters(ROW * 2., cx)))
            }
            _ => {
                let known = known.map(|known| div().text_color(colors(cx).muted).child(known));
                let is_off = matches!(self.list, List::Failed("tools.changes.off"));
                let help = is_off.then(|| to_settings(&self.run, cx)).into_iter().collect();
                page.child(message("history", says.unwrap_or_default(), help, cx).children(known))
            }
        }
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
