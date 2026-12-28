use std::{fs, path::Path, sync::atomic::AtomicU32, time::Instant};

use backend_core::{
    navigation::Place,
    organise::{List, ListId, ListKind, Listed, TagLook},
};

use crate::{
    Engine, Running,
    files::{FolderEvent, Look, OpenFolder},
    operations::Task,
};

use super::*;

struct Test {
    root: PathBuf,
    engine: Engine,
}

impl Test {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("saved-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(name);
        fs::create_dir_all(root.join("disk/inner")).unwrap();
        let test = Self { engine: Engine::new(&root.join("data")), root };
        for name in ["report.txt", "inner/old report.txt", "inner/other.txt"] {
            fs::write(test.disk().join(name), "text").unwrap();
        }
        test
    }

    fn disk(&self) -> PathBuf {
        self.root.join("disk")
    }

    /// Saves the search and opens it.
    fn open(&self, words: &str) -> (Running<FolderEvent>, OpenFolder) {
        let search = Some(LookFor { words: words.into(), folder: Some(self.disk()) });
        let list =
            List { id: ListId::NEW, kind: ListKind::Search, name: "Mine".into(), look: TagLook::default(), search };
        let id = self.engine.organise.save_list(list, Vec::new()).unwrap().next_blocking().unwrap().unwrap();
        self.engine.open(&Place::List(Listed::Saved(id)), Look::default()).unwrap()
    }
}

impl Drop for Test {
    fn drop(&mut self) {
        self.engine = Engine::new(Path::new(""));
        // A thread may hold the database for another moment.
        for _ in 0..300 {
            if fs::remove_dir_all(&self.root).is_ok() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

/// Waits until the list has these names.
fn wait_for(running: &Running<FolderEvent>, names: &[&str]) {
    let started = Instant::now();
    while let Some(event) = running.next_blocking() {
        assert!(started.elapsed() < Duration::from_secs(30));
        let rows = match event {
            FolderEvent::Rows(rows) => rows,
            FolderEvent::Failed { code, .. } => panic!("{code}"),
            _ => continue,
        };
        let mut found: Vec<&str> = rows.items.iter().map(|item| item.name.as_str()).collect();
        found.sort_unstable();
        if !rows.is_loading && found == names {
            return;
        }
    }
    panic!("the list ended");
}

#[test]
fn without_the_index_the_folders_are_read() {
    let test = Test::new();
    let (running, folder) = test.open("report");
    wait_for(&running, &["old report.txt", "report.txt"]);
    // Reading again finds what is new.
    fs::write(test.disk().join("report 3.txt"), "text").unwrap();
    folder.refresh();
    wait_for(&running, &["old report.txt", "report 3.txt", "report.txt"]);
    // Work of our own is seen at once, although nothing has a tag.
    let task = Task::Rename { item: test.disk().join("report.txt"), name: "report 1.txt".into() };
    let work = test.engine.operations.start(task).unwrap();
    while work.next_blocking().is_some() {}
    wait_for(&running, &["old report.txt", "report 1.txt", "report 3.txt"]);
}

#[test]
fn with_the_index_it_stays_current_by_itself() {
    let test = Test::new();
    let disk = test.disk();
    let find: crate::session::FindDrives = Arc::new(move |_, found| found(disk.clone()));
    let session = Session::new(&test.root.join("index"), Vec::new(), find, Arc::default()).unwrap();
    let session = test.engine.search.index().use_for_test(session);
    session.ask_drives();
    let (running, _folder) = test.open("report");
    wait_for(&running, &["old report.txt", "report.txt"]);
    fs::write(test.disk().join("inner/report new.txt"), "text").unwrap();
    wait_for(&running, &["old report.txt", "report new.txt", "report.txt"]);
    fs::rename(test.disk().join("report.txt"), test.disk().join("letter.txt")).unwrap();
    wait_for(&running, &["old report.txt", "report new.txt"]);
}

#[test]
fn everything_that_can_be_typed_works_in_it_also_without_saving_it() {
    let test = Test::new();
    let look = |words: &str| {
        let search = LookFor { words: words.into(), folder: Some(test.disk()) };
        test.engine.open(&Place::List(Listed::Found(search)), Look::default()).unwrap()
    };
    wait_for(&look("path:inner *.txt date:today").0, &["old report.txt", "other.txt"]);
    wait_for(&look("reprot kind:file").0, &["old report.txt", "report.txt"]);
    // A tag, and it goes along when an item gets the tag later.
    let organise = &test.engine.organise;
    let tag = List { id: ListId::NEW, kind: ListKind::Tag, name: "Tax".into(), look: TagLook::default(), search: None };
    let one = vec![test.disk().join("report.txt")];
    let tag = organise.save_list(tag, one).unwrap().next_blocking().unwrap().unwrap();
    let (running, _open) = look("tag:tax report");
    wait_for(&running, &["report.txt"]);
    let more = vec![test.disk().join("inner/old report.txt"), test.disk().join("inner/other.txt")];
    organise.mark(more, tag, true).unwrap().next_blocking().unwrap().unwrap();
    wait_for(&running, &["old report.txt", "report.txt"]);
    assert_eq!(test.engine.organise.now().lists.len(), 1, "the search itself is not saved");
}
