//! Opens files with other apps, and the clipboard and drag and drop of files.
//!
//! An error code that arrives from a job is ready for the language file. When the user says no
//! to a question from Windows, that is not an error and nothing arrives.

use std::{io, path::PathBuf, sync::mpsc, thread, time::Duration};

use backend_core::{
    logs::{Job, events},
    settings::Terminal,
};
use backend_system::{
    apps::{self, downloads_folder},
    folders::link_target,
    input,
    shell::{self, ShellError},
};

pub use backend_system::{
    apps::Editor,
    input::{Content, Dragged, is_pen},
    shell::{App, Template, TemplateContent, Verb},
};

use crate::{Cancel, Events, Running};

/// An app that copied files may answer a paste slowly. The window waits no longer than this.
const CLIPBOARD_LIMIT: Duration = Duration::from_millis(100);

/// Windows features around files.
#[derive(Clone, Copy)]
pub struct Shell;

/// What Windows can do with one file or folder. The quick part comes first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Offer {
    Kind {
        folder: bool,
        verbs: Vec<Verb>,
    },
    /// The apps for "Open with", best first. Only for files, and empty when there is none.
    Apps(Vec<App>),
}

impl Shell {
    /// Opens files with their default apps. Sends an error code for each one that failed.
    ///
    /// Without a default app, Windows shows its own chooser. Dropping the job skips the files
    /// that were not opened yet.
    pub fn open(&self, files: Vec<PathBuf>) -> io::Result<Running<&'static str>> {
        Running::start("open", move |events, cancel| {
            for file in files {
                if cancel.is_stopped() {
                    return;
                }
                tell(events, shell::open(&file));
            }
        })
    }

    /// Opens a file of ours, such as the settings, in the user's text editor.
    pub fn open_as_text(&self, file: PathBuf) -> io::Result<Running<&'static str>> {
        once("open-text", move || shell::open_as_text(&file))
    }

    /// Finds out what the right-click menu can offer for `file`.
    pub fn offers(&self, file: PathBuf) -> io::Result<Running<Offer>> {
        Running::start("offers", move |events, cancel| {
            let folder = file.is_dir();
            let heard = events.send(Offer::Kind { folder, verbs: shell::offered_verbs(&file) });
            if heard && !folder && !cancel.is_stopped() {
                // No list only means that the menu shows Windows' own chooser alone.
                events.send(Offer::Apps(shell::apps_for(&file).unwrap_or_default()));
            }
        })
    }

    /// Opens `file` with an app from [`Self::offers`]. Sends an error code when it failed.
    pub fn open_with(&self, file: PathBuf, app: App) -> io::Result<Running<&'static str>> {
        once("open-with", move || shell::open_with(&file, &app.id))
    }

    /// The code editors on this PC, best first. Sends one list.
    pub fn editors(&self) -> io::Result<Running<Vec<Editor>>> {
        Running::start("editors", |events, _| _ = events.send(apps::editors()))
    }

    /// Opens files or folders in the editor with the short name `chosen`, or in the first one found.
    pub fn open_in_editor(&self, items: Vec<PathBuf>, chosen: String) -> io::Result<Running<&'static str>> {
        once("editor", move || shell::open_in_editor(&items, &chosen))
    }

    /// Shows Windows' own app chooser, where the user can also set the default app.
    pub fn choose_app(&self, file: PathBuf) -> io::Result<Running<&'static str>> {
        once("choose-app", move || {
            // For a missing file Windows would ask for an app all the same.
            if let Err(error) = file.symlink_metadata() {
                let reason = ShellError::from(error);
                Job::start(events::FILE_OPEN).failed(reason.code());
                return Err(reason);
            }
            shell::choose_app(&file)
        })
    }

    /// The kinds of new files for the "New" menu. Give the chosen one to `Task::NewFrom`. Sends one answer.
    pub fn templates(&self) -> io::Result<Running<Vec<Template>>> {
        Running::start("templates", |events, _| {
            events.send(shell::templates());
        })
    }

    /// Where the user puts their own templates, to show that folder.
    pub fn template_folder(&self) -> Option<PathBuf> {
        shell::template_folder().ok()
    }

    /// Opens a folder in File Explorer, or shows a file selected in its folder.
    ///
    /// `place` can also be a Windows name such as `shell:ControlPanelFolder`.
    pub fn show_in_explorer(&self, place: PathBuf) -> io::Result<Running<&'static str>> {
        once("explorer", move || shell::open_in_file_explorer(place.as_os_str()))
    }

    /// Opens a terminal in `folder`. As administrator, Windows asks the user first.
    pub fn open_terminal(&self, folder: PathBuf, as_admin: bool, which: Terminal) -> io::Result<Running<&'static str>> {
        once("terminal", move || shell::open_terminal(&folder, as_admin, which))
    }

    /// The user's own folder.
    pub fn home_folder(&self) -> Option<PathBuf> {
        std::env::var_os("USERPROFILE").map(PathBuf::from)
    }

    /// The user's Downloads folder, also when they moved it to another drive.
    pub fn downloads(&self) -> Option<PathBuf> {
        downloads_folder()
    }

    /// Puts files on the Windows clipboard, so other apps can paste them too.
    pub fn put_on_clipboard(&self, files: &[PathBuf], cut: bool) -> Result<(), &'static str> {
        input::put_on_clipboard(files, cut).map_err(|reason| reason.code())
    }

    /// Shows a message in the corner of the screen. Sends once when the user clicks on it.
    pub fn show_notice(&self, title: String, text: String) -> io::Result<Running<()>> {
        Running::start("notice", move |events, _| {
            // Without the message the panel in the window still tells it.
            if shell::show_notice(&title, &text) == Ok(true) {
                events.send(());
            }
        })
    }

    /// Files on the clipboard, and whether they were cut.
    pub fn from_clipboard(&self) -> Option<(Vec<PathBuf>, bool)> {
        let (sender, files) = mpsc::channel();
        let read = move || {
            // When it took too long, nobody waits for the answer any more.
            let _ = sender.send(input::files_on_clipboard());
        };
        thread::Builder::new().name("clipboard".into()).spawn(read).ok()?;
        files.recv_timeout(CLIPBOARD_LIMIT).ok()?
    }

    /// Whether there are files to paste. Quick enough to ask before every menu.
    pub fn can_paste(&self) -> bool {
        input::has_files_on_clipboard()
    }

    /// Whether there is a picture or a text that can become a file. As quick as [`Self::can_paste`].
    pub fn has_content(&self) -> bool {
        input::has_content_on_clipboard()
    }

    /// The copied picture or text. The error is a short code.
    pub fn content(&self) -> io::Result<Running<Result<Content, &'static str>>> {
        Running::start("clipboard", |events, _| {
            events.send(input::content_on_clipboard().map_err(|reason| reason.code()));
        })
    }

    /// Takes cut files off the clipboard once they were moved, so they cannot be pasted twice.
    pub fn clear_cut_files(&self, moved: Vec<PathBuf>) -> io::Result<Running<()>> {
        Running::start("clipboard", move |_, _| input::clear_cut_files(&moved))
    }

    /// A place on this PC whose path was copied as text. Sends nothing when the clipboard holds anything else.
    ///
    /// The text may be private, so it goes no further than this look.
    pub fn copied_path(&self) -> io::Result<Running<PathBuf>> {
        Running::start("copied-path", move |events, _| {
            if let Some(path) = input::path_on_clipboard().filter(|path| path.exists()) {
                events.send(path);
            }
        })
    }

    /// Where a link or a shortcut leads. Sends nothing for other items.
    pub fn link_target(&self, item: PathBuf) -> io::Result<Running<PathBuf>> {
        Running::start("link-target", move |events, _| {
            if let Some(target) = link_target(&item) {
                events.send(target);
            }
        })
    }

    /// Drags files out of our window until the user lets go. Windows needs this on the window's thread.
    ///
    /// The window keeps getting events meanwhile, so call it from `cx.spawn` and outside of any
    /// `update`. Called inside one, the next event would find the app already in use.
    pub fn drag(&self, files: &[PathBuf]) -> Dragged {
        input::drag_out(files)
    }

    /// Whether the pointer is over the window that the mouse button was pressed in.
    pub fn is_over_own_window(&self) -> bool {
        input::is_over_own_window()
    }
}

/// A job of one step that cannot be stopped halfway.
fn once(
    name: &str,
    work: impl FnOnce() -> Result<(), ShellError> + Send + 'static,
) -> io::Result<Running<&'static str>> {
    Running::start(name, move |events: &Events<_>, _: &Cancel| tell(events, work()))
}

fn tell(events: &Events<&'static str>, result: Result<(), ShellError>) {
    if let Err(reason) = result
        && reason != ShellError::Cancelled
    {
        events.send(reason.code());
    }
}

#[cfg(test)]
#[path = "../tests/unit/shell.rs"]
mod tests;
