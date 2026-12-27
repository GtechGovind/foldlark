//! The work the box asks the engine for, and what it does with the answers.

use std::{ops::Range, path::Path, time::Duration};

use backend_core::{
    items::ItemPath,
    logs::{Job, events},
    search::Words,
};
use backend_engine::{
    Running,
    search::{Answer, State},
};
use gpui::{Context, ScrollStrategy, Window};

use super::{
    Palette,
    results::{Choice, Kind, place},
};
use crate::{
    app::{Backend, Command},
    ui::icons,
};

/// Enter waits this long for the files, so it opens the best result and not an old one.
const WAIT_FOR_FILES: Duration = Duration::from_millis(300);
/// Pixels of an app icon. Twice what is drawn, for sharp screens.
const ICON_EDGE: u32 = 48;

impl Palette {
    /// Lists the apps again, for new and removed ones.
    pub fn load_apps(&mut self, cx: &mut Context<Self>) {
        let Ok(job) = Backend::engine(cx).search.load_apps() else {
            self.message = Some("search.error.apps");
            return;
        };
        self.apps_job = Some(cx.spawn(async move |this, cx| {
            let Some(apps) = job.next().await else { return };
            // The window may be closing. Then nobody needs the answer. The same goes for the jobs below.
            let _ = this.update(cx, |this, cx| {
                match apps {
                    Ok(apps) => this.apps = apps,
                    Err(_) => this.message = Some("search.error.apps"),
                }
                this.list(cx);
            });
        }));
    }

    /// Starts again for the text, the scope and the group that are chosen now.
    pub fn search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.search_job, self.open_job, self.files_state) = (None, None, None);
        (self.enter_waits, self.message) = (None, None);
        (self.selected, self.moved) = (0, false);
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        let words = Words::parse(&self.text);
        // Files that still match stay until the answer comes, so the list does not blink.
        self.files.retain(|found| words.as_ref().is_some_and(|words| place(words, &found.item.name).is_some()));
        if let (Some(words), None | Some(Kind::Files)) = (words, self.only) {
            match Backend::engine(cx).search.files(words, self.scope(cx)) {
                Ok(job) => self.follow(job, window, cx),
                Err(_) => {
                    Job::start(events::SEARCH_RUN).failed("no_thread");
                    self.answer(Err("no_thread"), cx);
                }
            }
        } else {
            self.total = 0;
        }
        self.list(cx);
    }

    /// Shows the answers of a search as they come.
    pub fn follow(&mut self, job: Running<Result<Answer, &'static str>>, window: &mut Window, cx: &mut Context<Self>) {
        let answers = cx.spawn_in(window, async move |this, cx| {
            while let Some(answer) = job.next().await {
                let shown = this.update_in(cx, |this, window, cx| {
                    this.answer(answer, cx);
                    // Without the index, the first names are not the best ones yet.
                    if this.files_state != Some(State::ReadingFolders) {
                        this.enter_waited(window, cx);
                    }
                });
                if shown.is_err() {
                    return;
                }
            }
        });
        let patience = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(WAIT_FOR_FILES).await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.files_state.is_none() {
                    this.files_state = Some(State::ReadingFolders);
                    cx.notify();
                }
                this.enter_waited(window, cx);
            });
        });
        // Both are held here. A task inside another one still gets an answer after the outer one is dropped,
        // and then the files of older words would come back.
        self.search_job = Some([answers, patience]);
    }

    /// Does what Enter asked for while the files were still being searched.
    fn enter_waited(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(reveal) = self.enter_waits.take() {
            self.open_selected(reveal, window, cx);
        }
    }

    fn answer(&mut self, answer: Result<Answer, &'static str>, cx: &mut Context<Self>) {
        match answer {
            Ok(answer) => {
                (self.files, self.total, self.files_state) = (answer.found, answer.total, Some(answer.state));
            }
            Err(code) => {
                (self.files, self.total, self.files_state) = (Vec::new(), 0, Some(State::Complete));
                self.message = Some(match code {
                    "access_denied" => "search.error.denied",
                    "missing" | "not_found" | "drive_gone" => "search.error.missing",
                    _ => "search.error.files",
                });
            }
        }
        self.list(cx);
    }

    /// Makes sure the file is still there, because the index can be two seconds behind.
    pub fn open_file(&mut self, path: ItemPath, reveal: bool, window: &mut Window, cx: &mut Context<Self>) {
        let command = if reveal { Command::Reveal(path.clone()) } else { Command::Open(vec![path.clone()]) };
        let Ok(job) = Backend::engine(cx).search.still_there(path.clone()) else {
            return self.finish(command, window, cx);
        };
        self.open_job = Some(cx.spawn_in(window, async move |this, cx| {
            let gone = job.next().await == Some(false);
            let _ = this.update_in(
                cx,
                |this, window, cx| {
                    if gone { this.forget(&path, cx) } else { this.finish(command, window, cx) }
                },
            );
        }));
    }

    fn forget(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.files.retain(|found| found.path != path);
        self.total = self.total.saturating_sub(1);
        self.message = Some("search.gone");
        self.list(cx);
    }

    /// Asks for the icons of the apps on screen that have none yet.
    pub fn load_icons(&mut self, on_screen: Range<usize>, cx: &mut Context<Self>) {
        if self.icons_job.is_some() {
            return;
        }
        let ids = self.rows.get(on_screen).unwrap_or_default().iter().filter_map(|row| match row.choice() {
            Some(Choice::App(app)) if !self.icons.contains_key(&app.launch_id) => Some(app.launch_id.clone()),
            _ => None,
        });
        let ids: Vec<String> = ids.collect();
        if ids.is_empty() {
            return;
        }
        self.icons.extend(ids.iter().map(|id| (id.clone(), None)));
        self.icons_job = Backend::engine(cx).search.app_icons(ids, ICON_EDGE).ok().map(|job| {
            cx.spawn(async move |this, cx| {
                while let Some((id, icon)) = job.next().await {
                    let shown = this.update(cx, |this, cx| {
                        this.icons.insert(id, icon.map(icons::app));
                        cx.notify();
                    });
                    if shown.is_err() {
                        return;
                    }
                }
                // Other apps may have come on screen in the meantime. Drawing again asks for them.
                let _ = this.update(cx, |this, cx| {
                    this.icons_job = None;
                    cx.notify();
                });
            })
        });
    }
}
