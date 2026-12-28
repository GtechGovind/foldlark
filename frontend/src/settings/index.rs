//! The list of all file names on the page "Search": its state, its drives, and what is in it.

use std::time::{Duration, Instant};

use backend_engine::search::{Explore, IndexInfo, IndexState, TextIndexInfo, TextIndexState};
use gpui::{AnyElement, Context, IntoElement, ParentElement, StatefulInteractiveElement, Styled, Task, div, px};

use super::{
    SettingsView,
    controls::{button, switch},
    draw::row,
    explore::Explorer,
};
use crate::{
    app::Backend,
    ui::{
        text::{number, size, t, t_with},
        theme::{colors, letters},
    },
    window,
};

/// How often the numbers are read while drives are being read and the page is on the screen.
const REFRESH: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct IndexPage {
    info: Option<IndexInfo>,
    /// The same for the index of text.
    pub text: Option<TextIndexInfo>,
    /// Until the disk has done it, the old size would stay on the screen.
    pub is_deleting_text: bool,
    read_at: Option<Instant>,
    /// Set each time the page is drawn, so that nothing is read for a hidden tab.
    is_shown: bool,
    refresh: Option<Task<()>>,
    pub explored: Explorer,
}

impl SettingsView {
    /// The page was chosen.
    pub(super) fn open_index(&mut self, cx: &mut Context<Self>) {
        self.read_index(cx);
        if !self.index.explored.is_chosen() && self.has_names() {
            self.look_into(Explore::Kinds, cx);
        }
    }

    pub(super) fn read_index(&mut self, cx: &mut Context<Self>) {
        let info = Backend::engine(cx).search.info();
        let text = Backend::engine(cx).search.text_index_info();
        self.index.is_deleting_text &= text.disk > 0;
        let is_reading = self.index.is_deleting_text
            || matches!(info.state, IndexState::Starting | IndexState::Reading)
            || !matches!(text.state, TextIndexState::Off | TextIndexState::Ready | TextIndexState::Unavailable);
        self.index.info = Some(info);
        self.index.text = Some(text);
        self.index.read_at = Some(Instant::now());
        self.index.refresh = is_reading.then(|| {
            self.index.is_shown = false;
            cx.spawn(async move |view, cx| {
                cx.background_executor().timer(REFRESH).await;
                // The page may be closed by now.
                let _ = view.update(cx, |view, cx| {
                    view.index.refresh = None;
                    // The page starts again when it is drawn again.
                    if view.index.is_shown {
                        view.read_index(cx);
                    }
                });
            })
        });
        cx.notify();
    }

    /// The page is being drawn. Numbers from before it was hidden are read again.
    pub(super) fn index_is_shown(&mut self, cx: &mut Context<Self>) {
        self.index.is_shown = true;
        let is_old = self.index.read_at.is_none_or(|at| at.elapsed() > REFRESH);
        if is_old && self.index.refresh.is_none() {
            // Noted now, so that it is asked for once.
            self.index.read_at = Some(Instant::now());
            let view = cx.weak_entity();
            cx.defer(move |cx| {
                // The page may be closed by now.
                let _ = view.update(cx, |view, cx| view.read_index(cx));
            });
        }
    }

    pub(super) fn has_names(&self) -> bool {
        self.index.info.as_ref().is_some_and(|info| info.state != IndexState::Off && info.names > 0)
    }

    pub(super) fn index_drives(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let drives = &self.index.info.as_ref()?.drives;
        let rows = drives.iter().map(|drive| {
            let name = drive.root.to_string_lossy().trim_end_matches('\\').to_string();
            let count = if drive.skipped { String::new() } else { number(drive.names as usize) };
            let (view, letter) = (cx.weak_entity(), name.clone());
            let change = move |is_on: bool, _: &mut gpui::Window, cx: &mut gpui::App| {
                let letter = letter.clone();
                let _ = view.update(cx, |view, cx| view.search_drive(letter, is_on, cx));
            };
            let is_on = !self.now.index_skips.iter().any(|skip| skip.eq_ignore_ascii_case(&name));
            let control = div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(div().text_size(letters(13., cx)).text_color(colors(cx).muted).child(count))
                .child(switch(t_with("settings.index.drive", &name), is_on, change, cx));
            row(name, control)
        });
        let rows: Vec<_> = rows.collect();
        (!rows.is_empty()).then(|| div().children(rows).into_any_element())
    }

    fn search_drive(&mut self, letter: String, is_on: bool, cx: &mut Context<Self>) {
        let change = move |settings: &mut backend_core::settings::Settings| {
            settings.index_skips.retain(|skip| !skip.eq_ignore_ascii_case(&letter));
            if !is_on {
                settings.index_skips.push(letter.clone());
            }
        };
        self.change(change, cx);
    }

    pub(super) fn index_state(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(info) = &self.index.info else { return div().into_any_element() };
        let names = number(info.names as usize);
        let words = match info.state {
            IndexState::Off => t("settings.index.off").to_string(),
            IndexState::Starting => t("settings.index.starting").to_string(),
            IndexState::Reading => t_with("settings.index.reading", names),
            IndexState::Ready => t_with("settings.index.names", names),
        };
        let is_off = info.state == IndexState::Off;
        let build = button(Some("refresh"), "settings.index.build", t("settings.index.build"), cx).on_click(
            cx.listener(|view, _, _, cx| {
                let done = Backend::engine(cx).search.rebuild();
                view.after_index_work(done, cx);
            }),
        );
        let delete = button(Some("trash"), "settings.index.delete", t("settings.index.delete"), cx).on_click(
            cx.listener(|view, _, _, cx| {
                let done = Backend::engine(cx).search.forget();
                view.after_index_work(done, cx);
            }),
        );
        // Only a list that nobody uses can go.
        let delete = (is_off && info.disk > 0).then_some(delete);
        let memory = (!is_off).then(|| row(t("settings.index.memory"), size(info.memory)));
        let disk = (info.disk > 0).then(|| {
            let control = div().flex().items_center().gap(px(16.)).child(size(info.disk)).children(delete);
            row(t("settings.index.disk"), control)
        });
        div()
            .child(row(words, div().children((!is_off).then_some(build))))
            .children(memory)
            .children(disk)
            .into_any_element()
    }

    fn after_index_work(&mut self, done: std::io::Result<()>, cx: &mut Context<Self>) {
        if done.is_err() {
            window::tell("settings.problem.save", cx);
        }
        self.read_index(cx);
    }
}

#[cfg(test)]
impl IndexPage {
    pub fn is_watching(&self) -> bool {
        self.refresh.is_some()
    }
}

#[cfg(test)]
impl SettingsView {
    /// Shows numbers without an index.
    pub fn show_index(&mut self, info: IndexInfo, explored: backend_engine::search::Explored, cx: &mut Context<Self>) {
        self.index.info = Some(info);
        self.index.read_at = Some(Instant::now() + REFRESH * 1000);
        self.index.explored.show(explored);
        cx.notify();
    }
}
