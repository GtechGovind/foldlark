//! Opens files with other apps, and the clipboard, pins and settings file.

use std::io;

use backend_core::{
    items::ItemPath,
    navigation::{Place, is_remote},
};
use backend_engine::{Running, drive_tools::is_image, drives::Found, operations::Fetched};
use gpui::{Anchor, Context, SharedString, Window};
use gpui_component::{WindowExt, notification::Notification};

use super::links::folder_behind;
use super::{
    MainWindow,
    going::Step,
    words::{no_editor, no_terminal, not_opened, settings_problem},
};
use crate::{
    app::{Backend, Command, FileWork},
    files,
    ui::controls::text_button,
};

impl MainWindow {
    /// Files open in their app and folders open here. The first folder takes this tab, unless `in_new_tab`.
    pub(super) fn open_items(
        &mut self,
        items: Vec<ItemPath>,
        in_new_tab: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // What is in the Recycle Bin has another name there, so Windows could not open it well.
        if self.active_panes().is_some_and(|panes| panes.active().current().place == Place::RecycleBin)
            && items == self.selected(cx)
        {
            return self.tell("window.restore_first", window, cx);
        }
        let Ok(look) = Backend::engine(cx).drives.look(items) else {
            return self.tell("window.busy", window, cx);
        };
        let (asked_from, engine) = (self.current(), Backend::engine(cx).clone());
        // Not kept, because opening one thing must not cancel another.
        cx.spawn_in(window, async move |this, cx| {
            let (mut folders, mut files, mut packed) = (Vec::new(), Vec::new(), Vec::new());
            while let Some((path, found)) = look.next().await {
                match found {
                    Found::Folder => folders.push(path),
                    Found::Packed => packed.push(path),
                    Found::File if !is_remote(&path) => match folder_behind(&engine, &path).await {
                        Some(folder) => folders.push(folder),
                        None => files.push(path),
                    },
                    // What is gone fails to open like a file, with the right message.
                    Found::File | Found::Gone { .. } => files.push(path),
                }
            }
            // The window may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| {
                let mut folders = folders.into_iter().map(Place::Folder);
                // Someone who went on meanwhile must not be pulled back.
                if !in_new_tab
                    && let Some(place) = folders.next()
                    && this.current() == asked_from
                {
                    this.go_to(Step::To(place), window, cx);
                }
                folders.for_each(|place| this.open_behind(place, cx));
                this.open_files(files, window, cx);
                this.open_packed(packed, window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn open_files(&mut self, files: Vec<ItemPath>, window: &mut Window, cx: &mut Context<Self>) {
        let home = &Backend::engine(cx).home;
        files.iter().for_each(|file| home.opened(file, false));
        // Other apps cannot read a server, so they get a copy.
        let (on_servers, files): (Vec<_>, Vec<_>) = files.into_iter().partition(|file| is_remote(file));
        if !on_servers.is_empty() {
            self.work(FileWork::Open(on_servers), window, cx);
        }
        if files.is_empty() {
            return;
        }
        // A disc image came as a folder, because it opens like an archive. Images of hard disks become drives.
        let (images, files): (Vec<_>, Vec<_>) = files.into_iter().partition(|file| is_image(file));
        images.into_iter().for_each(|image| self.open_image(image, window, cx));
        if files.is_empty() {
            return;
        }
        let command = Command::OpenAndDownload(files.clone());
        self.guarded(files, command, |this, files, window, cx| this.open_now(files, window, cx), window, cx);
    }

    pub(super) fn open_now(&mut self, files: Vec<ItemPath>, window: &mut Window, cx: &mut Context<Self>) {
        self.tell_failures(Backend::engine(cx).shell.open(files), not_opened, window, cx);
    }

    pub(super) fn choose_app(&mut self, item: ItemPath, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = Backend::engine(cx).shell.choose_app(item);
        self.tell_failures(chosen, not_opened, window, cx);
    }

    /// In the editor the user chose, or the first one on this PC.
    pub(super) fn open_in_editor(&mut self, items: Vec<ItemPath>, window: &mut Window, cx: &mut Context<Self>) {
        let engine = Backend::engine(cx);
        let opened = engine.shell.open_in_editor(items, engine.settings.read(|settings| settings.editor.clone()));
        self.tell_failures(opened, no_editor, window, cx);
    }

    /// A message at the bottom that stays, with a button that runs `command`.
    pub(super) fn offer(
        &mut self,
        text: impl Into<SharedString>,
        button: &'static str,
        command: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        struct Offer;
        let run = self.run.clone();
        let offer =
            Notification::new().id::<Offer>().message(text).placement(Anchor::BottomCenter).autohide(false).action(
                move |_, _, cx| {
                    let (run, command) = (run.clone(), command.clone());
                    text_button("offer", button, false, cx).on_click(cx.listener(move |offer, _, window, cx| {
                        offer.dismiss(window, cx);
                        let (run, command) = (run.clone(), command.clone());
                        // The window may be busy with this click.
                        window.defer(cx, move |window, cx| run(command, window, cx));
                    }))
                },
            );
        window.push_notification(offer, cx);
    }

    pub(super) fn show_in_explorer(&mut self, place: ItemPath, window: &mut Window, cx: &mut Context<Self>) {
        let shown = Backend::engine(cx).shell.show_in_explorer(place);
        self.tell_failures(shown, not_opened, window, cx);
    }

    pub(super) fn put_on_clipboard(&mut self, cut: bool, window: &mut Window, cx: &mut Context<Self>) {
        let files = self.selected(cx);
        if self.open_archive(cx).is_some() {
            // Other apps can only paste files that are on the disk.
            return self.work(FileWork::Fetch { items: files, reason: Fetched::Clipboard }, window, cx);
        }
        self.put_files_on_clipboard(files, cut, window, cx);
    }

    pub(super) fn put_files_on_clipboard(
        &mut self,
        files: Vec<ItemPath>,
        cut: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if Backend::engine(cx).shell.put_on_clipboard(&files, cut).is_err() {
            return self.tell("window.clipboard_failed", window, cx);
        }
        files::set_cut(if cut { files } else { Vec::new() }, cx);
    }

    pub(super) fn paste(&mut self, to: ItemPath, window: &mut Window, cx: &mut Context<Self>) {
        files::set_cut(Vec::new(), cx);
        match Backend::engine(cx).shell.from_clipboard() {
            Some((items, true)) => self.work(FileWork::Move { items, to }, window, cx),
            Some((items, false)) => self.work(FileWork::Copy { items, to }, window, cx),
            None => self.tell("window.clipboard_failed", window, cx),
        }
    }

    /// Copied files become links, and a picture or a text becomes a file.
    pub(super) fn paste_special(&mut self, to: ItemPath, window: &mut Window, cx: &mut Context<Self>) {
        let shell = &Backend::engine(cx).shell;
        if let Some((items, _)) = shell.from_clipboard() {
            return self.choose_link(items, to, window, cx);
        }
        let Ok(reading) = shell.content() else { return self.tell("window.busy", window, cx) };
        cx.spawn_in(window, async move |this, cx| {
            let content = reading.next().await.unwrap_or(Err("failed"));
            // The window may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| match content {
                Ok(content) => this.work(FileWork::Paste { inside: to, content }, window, cx),
                Err(_) => this.tell("window.clipboard_failed", window, cx),
            });
        })
        .detach();
    }

    /// Asks for the kind of link, then makes one to each item in the folder `to`.
    pub(super) fn choose_link(
        &mut self,
        items: Vec<ItemPath>,
        to: ItemPath,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.open_archive(cx).is_some() || is_remote(&to) || items.iter().any(|item| is_remote(item)) {
            return self.tell("window.no_link", window, cx);
        }
        self.remember_paste(&FileWork::Link { items: items.clone(), to: to.clone() }, cx);
        self.transfers.update(cx, |transfers, cx| transfers.choose_link(items, to, window, cx));
    }

    pub(super) fn pin(&mut self, item: &ItemPath, window: &mut Window, cx: &mut Context<Self>) {
        let pinned = Backend::engine(cx).home.pin(item);
        self.tell_failures(pinned, |_| "window.pins_not_saved", window, cx);
    }

    pub(super) fn unpin(&mut self, item: &ItemPath, window: &mut Window, cx: &mut Context<Self>) {
        let unpinned = Backend::engine(cx).home.unpin(item);
        self.tell_failures(unpinned, |_| "window.pins_not_saved", window, cx);
    }

    pub(super) fn move_pin(&mut self, item: &ItemPath, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        let moved = Backend::engine(cx).home.move_pin(item, to);
        self.tell_failures(moved, |_| "window.pins_not_saved", window, cx);
    }

    /// Opens the settings file in the user's editor. The app follows every change.
    pub(super) fn edit_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(file) = Backend::engine(cx).settings.file_to_edit() else {
            return self.tell("window.busy", window, cx);
        };
        cx.spawn_in(window, async move |this, cx| {
            let Some(file) = file.next().await else { return };
            let _ = this.update_in(cx, |this, window, cx| match file {
                Ok(file) => {
                    let opened = Backend::engine(cx).shell.open_as_text(file);
                    this.tell_failures(opened, not_opened, window, cx);
                }
                Err(code) => this.tell(settings_problem(code), window, cx),
            });
        })
        .detach();
    }

    pub(super) fn open_terminal(
        &mut self,
        folder: ItemPath,
        as_admin: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let engine = Backend::engine(cx);
        let which = engine.settings.read(|settings| settings.terminal);
        let opened = engine.shell.open_terminal(folder, as_admin, which);
        self.tell_failures(opened, no_terminal, window, cx);
    }

    /// Shows a message for the first error code of a job. More would hide each other.
    pub(super) fn tell_failures(
        &mut self,
        job: io::Result<Running<&'static str>>,
        words: fn(&str) -> &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(job) = job else { return self.tell("window.busy", window, cx) };
        cx.spawn_in(window, async move |this, cx| {
            let mut told = false;
            // Read to the end, because dropping the job would stop it.
            while let Some(code) = job.next().await {
                if !std::mem::replace(&mut told, true) {
                    let _ = this.update_in(cx, |this, window, cx| this.tell(words(code), window, cx));
                }
            }
        })
        .detach();
    }
}
