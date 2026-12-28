use std::{path::PathBuf, time::Instant};

use backend_core::navigation::{Place, SavedWindow, Tabs};

use super::*;

/// A folder of its own under the system temp folder, removed at the end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("last-session-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    /// Like a new start of the app.
    fn start(&self) -> LastSession {
        LastSession::new(&Shared::new(&self.0))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn session(folder: &str) -> SavedSession {
    let tab = Tabs::new(Place::Folder(folder.into())).active().unwrap().save();
    let window = SavedWindow { place: None, tabs: vec![tab], active: 0, workspace: None };
    SavedSession { windows: vec![window], closed: Vec::new() }
}

#[test]
fn a_session_comes_back_once_and_the_newest_wins() {
    let folder = Folder::new("back");
    let first = folder.start();
    assert_eq!(first.take(), LastTime::Nothing);
    for number in 0..20 {
        first.save(session(&format!(r"C:\{number}")));
    }
    first.finish();
    let second = folder.start();
    second.prepare();
    assert_eq!(second.take(), LastTime::Session(session(r"C:\19")));
    assert_eq!(second.take(), LastTime::Nothing);
}

#[test]
fn a_session_that_ended_the_app_is_only_offered() {
    let folder = Folder::new("crash");
    let first = folder.start();
    first.save(session(r"C:\A"));
    first.finish();
    assert_eq!(folder.start().take(), LastTime::Session(session(r"C:\A")));
    // That one never saved anything, so it died. The same again after the second time.
    for _ in 0..2 {
        assert_eq!(folder.start().take(), LastTime::Crashed(session(r"C:\A")));
    }
    // A start that lived long enough to save makes it good again.
    let last = folder.start();
    last.save(session(r"C:\B"));
    last.finish();
    assert!(!folder.0.join(IN_USE).exists());
    assert_eq!(folder.start().take(), LastTime::Session(session(r"C:\B")));
}

#[test]
fn a_damaged_file_is_said_and_does_no_harm() {
    let folder = Folder::new("damaged");
    fs::write(folder.0.join(FILE), "{ half a fi").unwrap();
    assert_eq!(folder.start().take(), LastTime::Broken("broken"));
    let start = folder.start();
    start.save(session(r"C:\A"));
    start.finish();
    assert_eq!(folder.start().take(), LastTime::Session(session(r"C:\A")));
}

#[test]
fn the_same_session_is_not_written_twice_and_a_failure_is_tried_again() {
    let folder = Folder::new("same");
    let start = folder.start();
    start.save(session(r"C:\A"));
    start.finish();
    fs::remove_file(folder.0.join(FILE)).unwrap();
    start.save(session(r"C:\A"));
    start.finish();
    assert!(!folder.0.join(FILE).exists());
    // A folder in the way of the new file makes the save fail.
    let new = folder.0.join("session.json.new");
    fs::create_dir(&new).unwrap();
    start.save(session(r"C:\B"));
    start.finish();
    fs::remove_dir(&new).unwrap();
    start.save(session(r"C:\B"));
    start.finish();
    assert_eq!(folder.start().take(), LastTime::Session(session(r"C:\B")));
}

#[test]
fn a_disk_that_hangs_does_not_hold_the_window_up() {
    let folder = Folder::new("slow");
    let start = folder.start();
    start.memory().reading = Reading::Begun;
    let began = Instant::now();
    assert_eq!(start.take(), LastTime::Nothing);
    assert!(began.elapsed() < PATIENCE * 4);
}
