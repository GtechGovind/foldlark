use std::fs;

use super::*;
use crate::Engine;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("diagnostics-{name}-{}", std::process::id()));
        fs::create_dir_all(folder.join("logs")).unwrap();
        Self(folder)
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.0.join("logs").join(name), text).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_file_holds_exactly_what_the_user_has_seen() {
    let folder = Folder::new("export");
    folder.write("app.1.log", "{\"event\":\"older\"}\n");
    folder.write("app.log", "{\"event\":\"newer\"}\n");
    folder.write("crash-2026-01-01T00-00-00.000Z.txt", "version: 0.1.0\nplace: a.rs:3\n");
    folder.write("private.txt", "nothing of this");
    let diagnostics = Engine::new(&folder.0).diagnostics;
    let report = diagnostics.look().unwrap().next_blocking().unwrap().unwrap();
    assert_eq!(report.crashes, 1);
    let lines: Vec<_> = report.lines.iter().map(String::as_str).skip(1).collect();
    let crash = ["", "crash-2026-01-01T00-00-00.000Z", "version: 0.1.0", "place: a.rs:3", ""];
    assert_eq!(lines, [&crash[..], &["{\"event\":\"older\"}", "{\"event\":\"newer\"}"]].concat());

    // The log goes on, but that was not on the screen.
    folder.write("app.log", "{\"event\":\"later\"}\n");
    let file = folder.0.join("report.txt");
    diagnostics.save(report.clone(), file.clone()).unwrap().next_blocking().unwrap().unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap().lines().collect::<Vec<_>>(), *report.lines);
    let nowhere = folder.0.join("missing").join("report.txt");
    assert_eq!(diagnostics.save(report, nowhere).unwrap().next_blocking(), Some(Err("not_found")));
}

#[test]
fn a_long_log_gives_its_newest_whole_lines() {
    let folder = Folder::new("long");
    folder.write("app.log", "first line\nsecond\nthird\n");
    let path = folder.0.join("logs").join("app.log");
    assert_eq!(end_of(&path, 15).unwrap(), "second\nthird\n");
    assert_eq!(end_of(&path, 100).unwrap(), "first line\nsecond\nthird\n");
    assert_eq!(end_of(&folder.0.join("none"), 100).unwrap(), "");
}
