//! The work the box asks the engine for, and what it does with the answers.

use std::{ops::Range, path::Path, time::Duration};

use backend_core::{
    items::{Item, ItemKind, ItemPath},
    logs::{Job, events},
    search::Words,
};
use backend_engine::{
    Running,
    home::HomeEvent,
    search::{Answer, App, Found, State},
};
use gpui::{AppContext, Context, ScrollStrategy, Window};

use super::{
    Palette,
    results::{Choice, Kind, place},
    words::mistake,
};
use crate::{
    app::{Backend, Command},
    preview::Cover,
    ui::icons,
};

/// Enter waits this long for the files, so it opens the best result and not an old one.
const WAIT_FOR_FILES: Duration = Duration::from_millis(300);
/// Pixels of an app icon. Twice what is drawn, for sharp screens.
const ICON_EDGE: u32 = 56;
/// What comes sooner than this gets no placeholder, so nothing flashes.
const SLOW: Duration = Duration::from_millis(100);
/// Someone who holds an arrow key down passes many files. Only where they stop is read.
const SETTLE: Duration = Duration::from_millis(60);
/// Of the apps and of the folders that are used most.
const OFTEN: usize = 2;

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

    /// Finds what is used most, for the time before anything is typed.
    pub fn load_often(&mut self, cx: &mut Context<Self>) {
        // Without an answer the group is left out.
        let Ok(job) = Backend::engine(cx).home.page() else { return };
        self.often_job = Some(cx.spawn(async move |this, cx| {
            while let Some(event) = job.next().await {
                let HomeEvent::Page(page) = event else { continue };
                let apps = page.apps.into_iter().take(OFTEN);
                let apps = apps.map(|app| Choice::App(App { name: app.name, launch_id: app.id }));
                let folders = page.folders.into_iter().take(OFTEN).map(|folder| Choice::File(as_found(folder.path)));
                let often = apps.chain(folders).collect();
                let shown = this.update(cx, |this, cx| {
                    this.often = often;
                    if this.text.is_empty() {
                        this.list(cx);
                    }
                });
                if shown.is_err() {
                    return;
                }
            }
        }));
    }

    /// Reads the names of the workspaces again, because a window may have made one.
    pub fn load_workspaces(&mut self, cx: &mut Context<Self>) {
        // Without an answer the group is left out.
        let Ok(job) = Backend::engine(cx).workspaces.names() else { return };
        self.workspaces_job = Some(cx.spawn(async move |this, cx| {
            let Some(names) = job.next().await else { return };
            let _ = this.update(cx, |this, cx| {
                match names {
                    Ok(names) => this.workspaces = names.into_iter().map(Into::into).collect(),
                    Err(_) => this.message = Some("search.error.workspaces"),
                }
                this.list(cx);
            });
        }));
    }

    /// Shows what is inside the selected file, a moment after the user stopped at it.
    pub fn look_inside(&mut self, cx: &mut Context<Self>) {
        let file = match self.selected() {
            Some(Choice::File(found)) if !self.text.is_empty() => Some(found),
            _ => None,
        };
        let of = file.map(|found| (found.path.clone(), found.item.kind, found.item.modified));
        if of == self.inside {
            return;
        }
        self.inside = of.clone();
        self.cover = None;
        self.cover_job = of.map(|(path, kind, version)| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SETTLE).await;
                let _ = this.update(cx, |this, cx| {
                    let cover = cx.new(|cx| Cover::new(10., cx));
                    cover.update(cx, |cover, cx| cover.show(&path, kind, version, cx));
                    this.cover = Some(cover);
                    cx.notify();
                });
            })
        });
    }

    /// Ends the search with what was found so far.
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        (self.search_job, self.files_state) = (None, Some(State::Complete));
        self.list(cx);
    }

    /// Starts again for the text, the scope and the group that are chosen now.
    pub fn search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.search_job, self.open_job, self.files_state) = (None, None, None);
        (self.enter_waits, self.message, self.is_slow) = (None, None, false);
        (self.selected, self.moved) = (0, false);
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        let words = Words::parse(&self.text);
        // Files that still match stay until the answer comes, so the list does not blink.
        // What is inside them or how large they are is not known here, so such a search begins empty.
        let names_tell = words.as_ref().filter(|words| words.is_plain());
        self.files.retain(|found| names_tell.is_some_and(|words| place(words, &found.item.name).is_some()));
        self.inside_files = None;
        let organise = &Backend::engine(cx).organise;
        self.mistake = words.as_ref().and_then(|words| mistake(words, organise.unknown_tag(words)));
        if let (true, Some(words)) = (Kind::is_on_disk(words.as_ref()), words) {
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
                    if !matches!(this.files_state, Some(State::ReadingFolders | State::ReadingFiles)) {
                        this.enter_waited(window, cx);
                    }
                });
                if shown.is_err() {
                    return;
                }
            }
        });
        let patience = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(SLOW).await;
            let _ = this.update(cx, |this, cx| {
                if this.files_state != Some(State::Complete) {
                    this.is_slow = true;
                    this.list(cx);
                }
            });
            cx.background_executor().timer(WAIT_FOR_FILES - SLOW).await;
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
                self.inside_files = answer.inside;
            }
            Err(code) => {
                (self.files, self.total, self.files_state) = (Vec::new(), 0, Some(State::Complete));
                self.inside_files = None;
                self.message = Some(match code {
                    "bad_pattern" => "search.error.pattern",
                    "too_slow" => "search.error.slow",
                    code if code.starts_with("plugin_") => "search.error.inside",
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

/// A folder that is used a lot, as if it was searched.
fn as_found(path: ItemPath) -> Found {
    let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
    let item =
        Item { name, kind: ItemKind::Folder, size: 0, modified: None, hidden: false, system: false, cloud_only: false };
    Found { path, item, rank: 0 }
}
