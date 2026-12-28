//! The page that brings photos from a camera, a phone or a memory card.
//!
//! It follows what is plugged in, says how much is new, and starts the import. The import itself is file work
//! like any other, so its progress, pause and undo are where they always are.

mod browse;
mod draw;
#[cfg(test)]
#[path = "../../../tests/unit/tools/import.rs"]
mod tests;

use std::path::PathBuf;

use backend_core::settings::Settings;
use backend_engine::{
    cameras::OnCamera,
    operations::{Import, Source, What},
};
use gpui::{App, Context, FocusHandle, Focusable, PathPromptOptions, Task, Window};

use self::browse::Browse;
use crate::{
    app::{Backend, Command, FileWork, Run, change_settings},
    ui::text::t,
};

pub struct ImportView {
    run: Run,
    /// Without a split view. The pane says it when it draws the page.
    pub(super) is_alone: bool,
    focus: FocusHandle,
    /// `None` until Windows has answered once.
    cameras: Option<Vec<Source>>,
    chosen: Option<Source>,
    /// What is on the chosen one, as far as it was counted. An error is a fixed short reason.
    found: Result<OnCamera, &'static str>,
    /// Our import from here runs. A second one would only wait and then find nothing.
    /// The import that runs.
    importing: Option<Import>,
    /// The files of a phone, when the user wants to see them.
    browse: Option<Browse>,
    // Dropping a task cancels its work.
    looking: Task<()>,
    _watching: Task<()>,
}

impl ImportView {
    pub fn new(run: Run, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let watching = Backend::engine(cx).cameras.watch().ok().map(|cameras| {
            cx.spawn(async move |this, cx| {
                while let Some(cameras) = cameras.next().await {
                    if this.update(cx, |this: &mut Self, cx| this.show_cameras(cameras, cx)).is_err() {
                        break;
                    }
                }
            })
        });
        Self {
            run,
            is_alone: true,
            focus,
            // Without a thread there is nothing to wait for.
            cameras: watching.is_none().then(Vec::new),
            chosen: None,
            found: Ok(OnCamera::default()),
            importing: None,
            browse: None,
            looking: Task::ready(()),
            _watching: watching.unwrap_or(Task::ready(())),
        }
    }

    /// Something was plugged in, taken out or unlocked.
    fn show_cameras(&mut self, cameras: Vec<Source>, cx: &mut Context<Self>) {
        let stays = self.chosen.as_ref().is_some_and(|chosen| cameras.contains(chosen));
        let next = if stays { self.chosen.clone() } else { cameras.first().cloned() };
        self.cameras = Some(cameras);
        if !stays {
            self.choose(next, cx);
        } else if self.found.is_err() {
            // It may be unlocked now.
            self.look_again(cx);
        }
        cx.notify();
    }

    fn choose(&mut self, camera: Option<Source>, cx: &mut Context<Self>) {
        self.chosen = camera;
        self.browse = None;
        self.look_again(cx);
    }

    /// Copies from the browser of a phone are imports too. When one of them ends, ours still runs.
    pub fn work_ended(&mut self, ended: &Import, cx: &mut Context<Self>) {
        if self.importing.as_ref().is_none_or(|ours| ours == ended) {
            self.look_again(cx);
        }
    }

    /// Counts what is new, such as after an import or in another folder.
    pub fn look_again(&mut self, cx: &mut Context<Self>) {
        self.importing = None;
        self.found = Ok(OnCamera::default());
        self.looking = Task::ready(());
        cx.notify();
        let Some(import) = self.import(cx) else { return };
        let Ok(looking) = Backend::engine(cx).cameras.look(import) else {
            self.found = Err("failed");
            return;
        };
        self.looking = cx.spawn(async move |this, cx| {
            while let Some(found) = looking.next().await {
                let shown = this.update(cx, |this, cx| {
                    this.found = found;
                    cx.notify();
                });
                if shown.is_err() {
                    break;
                }
            }
        });
    }

    /// `None` without a camera or without a folder to go to.
    fn import(&self, cx: &App) -> Option<Import> {
        let engine = Backend::engine(cx);
        Some(Import {
            from: self.chosen.clone()?,
            what: What::New { undated: t("tools.import.undated").into() },
            to: engine.photos.import_folder(&engine.settings)?,
        })
    }

    /// Whether pressing Import would do something.
    fn can_import(&self) -> bool {
        self.importing.is_none() && self.found.is_ok_and(|found| found.new + found.unsure > 0)
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(import) = self.import(cx).filter(|_| self.can_import()) else { return };
        self.importing = Some(import.clone());
        self.work(import, window, cx);
        cx.notify();
    }

    fn work(&self, import: Import, window: &mut Window, cx: &mut Context<Self>) {
        let run = self.run.clone();
        // The window may read this page to answer, so it runs once we are done.
        window.defer(cx, move |window, cx| run(Command::Work(FileWork::Import(import)), window, cx));
    }

    fn change_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_folder(window, cx, |this, folder, _, cx| {
            let folder = folder.to_string_lossy().into_owned();
            change_settings(move |settings: &mut Settings| settings.import_folder = folder, cx);
            this.look_again(cx);
        });
    }

    fn ask_folder(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, PathBuf, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let options = PathPromptOptions { files: false, directories: true, multiple: false, prompt: None };
        let chosen = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |this, cx| {
            // Nothing comes when the user closes the question.
            let Ok(Ok(Some(folders))) = chosen.await else { return };
            let Some(folder) = folders.into_iter().next() else { return };
            // The page may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| then(this, folder, window, cx));
        })
        .detach();
    }
}

impl Focusable for ImportView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
