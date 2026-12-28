//! Archives: extracting, testing and making them, and what happens with files that are in an open one.

use backend_core::{
    actions::ActionId,
    items::{ItemKind, ItemPath},
    navigation::Place,
};
use backend_engine::{
    archives::{InArchive, is_archive},
    operations::{Fetched, Layout},
};
use gpui::{Context, PathPromptOptions, Window};

use super::{MainWindow, going::Step, pane::Pane, words::not_opened};
use crate::{
    app::{Backend, FileWork},
    files, tools,
    ui::text::t,
};

impl MainWindow {
    /// The archive that the active pane shows.
    pub(super) fn open_archive(&self, cx: &Context<Self>) -> Option<InArchive> {
        self.active_pane().and_then(Pane::shown_folder).and_then(|folder| folder.read(cx).archive().cloned())
    }

    /// Whether these are in the archive on screen. The preview offers more than a menu does there.
    pub(super) fn are_packed(&self, items: &[ItemPath], cx: &Context<Self>) -> bool {
        let place = self.active_panes().map(|panes| &panes.active().current().place);
        let Some(Place::Folder(folder)) = place else { return false };
        self.open_archive(cx).is_some() && items.iter().any(|item| item.starts_with(folder))
    }

    /// False when `id` has nothing to do with archives.
    pub(super) fn archive_action(
        &mut self,
        id: ActionId,
        folder: ItemPath,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let layout = match id {
            ActionId::ExtractHere | ActionId::ExtractTo => Layout::Here,
            ActionId::ExtractToFolder => Layout::Folder,
            ActionId::ExtractSmart => Layout::Smart,
            ActionId::TestArchive => {
                let archives = self.chosen_archives(cx).unwrap_or_default();
                self.work(FileWork::Test(archives), window, cx);
                return true;
            }
            ActionId::MakeArchive => {
                let one =
                    self.active_pane().and_then(Pane::shown_folder).and_then(|view| view.read(cx).only_selected());
                let kind = one.map_or(ItemKind::Folder, |(_, item)| item.kind);
                tools::make_archive(self.selected(cx), kind, folder, self.run.clone(), window, cx);
                return true;
            }
            _ => return false,
        };
        // Beside an open archive, and not in it.
        let to = self.open_archive(cx).map_or(folder, |open| open.beside);
        // Single files of an open archive are simply copied out of it.
        let work = match self.chosen_archives(cx) {
            Some(archives) => FileWork::Extract { archives, to, layout },
            None => FileWork::Copy { items: self.selected(cx), to },
        };
        if id == ActionId::ExtractTo {
            self.choose_target(work, window, cx);
        } else {
            self.work(work, window, cx);
        }
        true
    }

    /// The selected archives, or the open one when nothing is selected. `None` when it is about something else.
    fn chosen_archives(&self, cx: &Context<Self>) -> Option<Vec<ItemPath>> {
        let facts = self.active_pane()?.facts(cx);
        match facts.selected {
            0 => self.open_archive(cx).map(|open| vec![open.archive]),
            _ => facts.only_archives.then(|| self.selected(cx)),
        }
    }

    /// Asks for the folder with Windows' own dialog, and then does `work` there.
    fn choose_target(&mut self, work: FileWork, window: &mut Window, cx: &mut Context<Self>) {
        let prompt = Some(t("window.extract_to").into());
        let chosen =
            cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt });
        cx.spawn_in(window, async move |this, cx| {
            let chosen = chosen.await;
            // The window may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| {
                let folder = match chosen {
                    Ok(Ok(Some(folders))) => folders.into_iter().next(),
                    Ok(Ok(None)) => None,
                    _ => return this.tell("window.no_chooser", window, cx),
                };
                let Some(folder) = folder else { return };
                let work = match work {
                    FileWork::Extract { archives, layout, .. } => FileWork::Extract { archives, to: folder, layout },
                    FileWork::Copy { items, .. } => FileWork::Copy { items, to: folder },
                    other => other,
                };
                this.work(work, window, cx);
            });
        })
        .detach();
    }

    /// Files that were in an archive are on the disk now, each in the order of `items`.
    pub(super) fn taken_out(
        &mut self,
        items: &[ItemPath],
        reason: Fetched,
        files: Vec<ItemPath>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match reason {
            Fetched::Open => {
                // An archive in an archive opens here too. Its password is known now.
                let (inner, others): (Vec<_>, Vec<_>) = items.iter().zip(files).partition(|(item, _)| is_archive(item));
                let engine = Backend::engine(cx);
                others.iter().for_each(|(item, _)| engine.home.opened(item, false));
                if !others.is_empty() {
                    let opened = engine.shell.open(others.into_iter().map(|(_, file)| file).collect());
                    self.tell_failures(opened, not_opened, window, cx);
                }
                // Someone who went on meanwhile must not be pulled back.
                let is_here = |item: &ItemPath| {
                    self.current().is_some_and(
                        |(_, place)| matches!(&place, Place::Folder(folder) if Some(folder.as_path()) == item.parent()),
                    )
                };
                if let Some((item, _)) = inner.first()
                    && is_here(item)
                {
                    self.go_to(Step::To(Place::Folder((*item).clone())), window, cx);
                }
            }
            Fetched::Clipboard => self.put_files_on_clipboard(files, false, window, cx),
            Fetched::Drag => {
                if !files::packed_files_ready(items, files, window, cx) {
                    self.tell("window.drag_again", window, cx);
                }
            }
        }
    }

    /// Opens files that are in an archive. They have to be taken out first.
    pub(super) fn open_packed(&mut self, items: Vec<ItemPath>, window: &mut Window, cx: &mut Context<Self>) {
        if !items.is_empty() {
            let work = FileWork::Fetch { items, reason: Fetched::Open };
            self.work(work, window, cx);
        }
    }
}
