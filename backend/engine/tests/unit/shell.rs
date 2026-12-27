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
