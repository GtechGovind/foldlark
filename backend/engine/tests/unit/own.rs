use std::{
    sync::atomic::{AtomicU32, Ordering},
    time::Instant,
};

use super::*;

struct TestFolder(PathBuf);

impl TestFolder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("engine-own-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(program: &str, arguments: &str, items: Vec<ItemPath>, folder: &TestFolder) -> Vec<&'static str> {
    let command = OwnCommand { name: "Mine".into(), program: program.into(), arguments: arguments.into() };
    let job = Shell.run_own(command, items, folder.0.clone()).unwrap();
    std::iter::from_fn(|| job.next_blocking()).collect()
}

#[test]
fn a_program_starts_once_for_each_item_in_the_open_folder() {
    let folder = TestFolder::new();
    let script = folder.0.join("own.cmd");
    fs::write(&script, "@echo off\r\necho %~1> \"%~n1.out\"\r\n").unwrap();
    let items: Vec<ItemPath> = (0..12).map(|number| folder.0.join(format!("a {number}.txt"))).collect();
    assert!(run(script.to_str().unwrap(), "{item}", items.clone(), &folder).is_empty());
    // The last ones may still run when all have started.
    let started = Instant::now();
    let is_done = || (0..12).all(|number| folder.0.join(format!("a {number}.out")).exists());
    while !is_done() {
        assert!(started.elapsed() < Duration::from_secs(20));
        thread::sleep(LOOK_EVERY);
    }
}

#[test]
fn a_reason_that_hits_every_item_is_told_once() {
    let folder = TestFolder::new();
    let items = vec![folder.0.join("a"), folder.0.join("b")];
    assert_eq!(run(r"C:\no-such-7f3a\tool.exe", "{item}", items.clone(), &folder), ["not_found"]);
    assert_eq!(run("cmd", "/c del {item}", items, &folder), ["would_run_names"]);
}

#[test]
fn only_old_lists_are_removed_before_printing() {
    let folder = TestFolder::new();
    let old = folder.0.join("list-1.txt");
    fs::write(&old, "old").unwrap();
    fs::write(folder.0.join("other.txt"), "other").unwrap();
    let long_ago = SystemTime::now() - 2 * KEEP_PRINTED;
    fs::File::options().write(true).open(&old).unwrap().set_modified(long_ago).unwrap();
    let first = write_for_print(&folder.0, "ä").unwrap();
    let second = write_for_print(&folder.0, "b").unwrap();
    assert_eq!(fs::read_to_string(&first).unwrap(), "\u{feff}ä");
    assert!(!old.exists() && second.exists() && folder.0.join("other.txt").exists());
}
