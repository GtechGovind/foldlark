//! Opens files with other apps, and the clipboard and drag and drop of files.
//!
//! An error code that arrives from a job is ready for the language file. When the user says no
//! to a question from Windows, that is not an error and nothing arrives.

use std::{io, path::PathBuf, sync::mpsc, thread, time::Duration};

use backend_core::logs::{Job, events};
use backend_system::{
    apps::downloads_folder,
    input,
    shell::{self, ShellError},
};

pub use backend_system::{
    input::Dragged,
    shell::{App, Verb},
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

    /// Runs a verb from [`Self::offers`], such as Print. Sends an error code when it failed.
    pub fn run_verb(&self, file: PathBuf, verb: Verb) -> io::Result<Running<&'static str>> {
        once("verb", move || shell::run_verb(&file, verb))
    }

    /// Opens a folder in File Explorer, or shows a file selected in its folder.
    ///
    /// `place` can also be a Windows name such as `shell:ControlPanelFolder`.
    pub fn show_in_explorer(&self, place: PathBuf) -> io::Result<Running<&'static str>> {
        once("explorer", move || shell::open_in_file_explorer(place.as_os_str()))
    }

    /// Opens a terminal in `folder`. As administrator, Windows asks the user first.
    pub fn open_terminal(&self, folder: PathBuf, as_admin: bool) -> io::Result<Running<&'static str>> {
        once("terminal", move || shell::open_terminal(&folder, as_admin))
    }

    /// The user's Downloads folder, also when they moved it to another drive.
    pub fn downloads(&self) -> Option<PathBuf> {
        downloads_folder()
    }

    /// Puts files on the Windows clipboard, so other apps can paste them too.
    pub fn put_on_clipboard(&self, files: &[PathBuf], cut: bool) -> Result<(), &'static str> {
        input::put_on_clipboard(files, cut).map_err(|reason| reason.code())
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

    /// Takes cut files off the clipboard once they were moved, so they cannot be pasted twice.
    pub fn clear_cut_files(&self, moved: Vec<PathBuf>) -> io::Result<Running<()>> {
        Running::start("clipboard", move |_, _| input::clear_cut_files(&moved))
    }

    /// Drags files out of our window until the user lets go. Windows needs this on the window's thread.
    ///
    /// The window keeps getting events meanwhile, so call it from `cx.spawn` and outside of any
    /// `update`. Called inside one, the next event would find the app already in use.
    pub fn drag(&self, files: &[PathBuf]) -> Dragged {
        input::drag_out(files)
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
mod tests {
    use super::*;
    use std::{
        fs,
        path::Path,
        sync::atomic::{AtomicU32, Ordering},
        time::Instant,
    };

    /// A folder of its own for one test, removed afterwards.
    struct Temp(PathBuf);

    impl Temp {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let name = format!("explorer-shell-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
            let folder = std::env::temp_dir().join(name);
            fs::create_dir(&folder).unwrap();
            Self(folder)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn all<T: Send + 'static>(job: io::Result<Running<T>>) -> Vec<T> {
        let job = job.unwrap();
        std::iter::from_fn(|| job.next_blocking()).collect()
    }

    #[test]
    fn a_file_has_a_kind_first_and_then_its_apps() {
        let folder = Temp::new();
        let file = folder.0.join("notes.txt");
        fs::write(&file, "text").unwrap();
        let offers = all(Shell.offers(file));
        assert!(matches!(&offers[..], [Offer::Kind { folder: false, .. }, Offer::Apps(apps)] if !apps.is_empty()));
    }

    #[test]
    fn a_folder_has_no_apps() {
        let folder = Temp::new();
        let offers = all(Shell.offers(folder.0.clone()));
        assert!(matches!(&offers[..], [Offer::Kind { folder: true, .. }]));
    }

    #[test]
    fn a_file_without_an_ending_has_an_empty_list() {
        let offers = all(Shell.offers(PathBuf::from(r"C:\no-such-folder-7f3a\LICENSE")));
        assert_eq!(offers, [Offer::Kind { folder: false, verbs: Vec::new() }, Offer::Apps(Vec::new())]);
    }

    #[test]
    fn every_file_that_fails_is_told() {
        // Missing files are refused before Windows hears of them, so nothing is started.
        let missing = |name: &str| Path::new(r"C:\no-such-folder-7f3a").join(name);
        assert_eq!(all(Shell.open(vec![missing("a.txt"), missing("b.txt")])), ["not_found", "not_found"]);
        assert_eq!(all(Shell.run_verb(missing("a.txt"), Verb::Print)), ["not_found"]);
        assert_eq!(all(Shell.show_in_explorer(missing("a.txt"))), ["not_found"]);
        assert_eq!(all(Shell.choose_app(missing("a.txt"))), ["not_found"]);
        let app = App { name: "none".into(), id: "none".into() };
        assert_eq!(all(Shell.open_with(missing("a.txt"), app)), ["not_found"]);
    }

    #[test]
    fn saying_no_to_windows_is_not_an_error() {
        assert_eq!(all(once("test", || Err(ShellError::Cancelled))), [""; 0]);
        assert_eq!(all(once("test", || Err(ShellError::NoApp))), ["no_app"]);
    }

    #[test]
    fn asking_does_not_hold_the_window() {
        let start = Instant::now();
        let job = Shell.offers(PathBuf::from(r"C:\no-such-folder-7f3a\a.txt"));
        assert!(start.elapsed() < Duration::from_millis(16));
        drop(job);
    }

    #[test]
    fn nothing_to_copy_has_a_code() {
        assert_eq!(Shell.put_on_clipboard(&[], false), Err("nothing_selected"));
    }
}
