use std::{
    fs,
    path::Path,
    sync::atomic::{AtomicU32, Ordering},
    time::Duration,
};

use backend_core::organise::{ListKind, TagLook};

use super::*;
use crate::{
    archives::Archives,
    git::Git,
    operations::{Event, Operations, Task},
};

/// A folder of its own with the app's data beside the files. It is removed at the end.
struct Test {
    root: PathBuf,
    organise: Organise,
    operations: Operations,
}

impl Test {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("organise-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(name);
        fs::create_dir(&root).unwrap();
        let root = PathBuf::from(fs::canonicalize(&root).unwrap().to_str().unwrap().trim_start_matches(r"\\?\"));
        let shared = Shared::new(&root.join("data"));
        Self {
            root,
            organise: Organise::new(&shared),
            operations: Operations::new(&shared, &Archives::new(&shared.data)),
        }
    }

    fn file(&self, name: &str) -> PathBuf {
        let path = self.root.join(name);
        fs::write(&path, name).unwrap();
        path
    }

    fn tag(&self, name: &str, items: &[&PathBuf]) -> ListId {
        let list =
            List { id: ListId::NEW, kind: ListKind::Tag, name: name.into(), look: TagLook::default(), search: None };
        let items = items.iter().map(|item| item.to_path_buf()).collect();
        done(self.organise.save_list(list, items)).unwrap()
    }

    /// The tags of the item at this path.
    fn tags(&self, path: &Path) -> Vec<String> {
        let now = self.organise.now();
        let lists = now.of(path).map(|marks| marks.lists.clone()).unwrap_or_default();
        lists.iter().map(|id| now.list(*id).unwrap().name.clone()).collect()
    }

    fn look_at_the_disk(&self) {
        self.organise.load().unwrap();
        self.organise.find_moved().unwrap();
    }
}

impl Drop for Test {
    fn drop(&mut self) {
        let shared = Shared::new(Path::new(""));
        (self.organise, self.operations) =
            (Organise::new(&shared), Operations::new(&shared, &Archives::new(&shared.data)));
        for _ in 0..100 {
            if fs::remove_dir_all(&self.root).is_ok() {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
}

fn done<T: Send + 'static>(running: io::Result<Running<Answer<T>>>) -> Answer<T> {
    running.unwrap().next_blocking().unwrap()
}

#[test]
fn everyone_hears_of_a_change_and_it_is_there_after_a_restart() {
    let test = Test::new();
    let file = test.file("a.txt");
    let news = test.organise.watch();
    assert!(news.recv_blocking().unwrap().lists.is_empty());
    let red = test.tag("red", &[&file]);
    assert_eq!(news.recv_blocking().unwrap().items_of(red).count(), 1);
    done(test.organise.save_note(file.clone(), " call back ".into())).unwrap();
    assert_eq!(&*news.recv_blocking().unwrap().of(&file).unwrap().note, "call back");
    assert!(all_have(&test.organise.now(), std::slice::from_ref(&file), red));

    let later = Organise::new(&Shared::new(&test.root.join("data")));
    let now = later.watch().recv_blocking().unwrap();
    assert_eq!((now.items_of(red).count(), &*now.of(&file).unwrap().note), (1, "call back"));
    // The file itself was not touched.
    assert_eq!(fs::read_to_string(&file).unwrap(), "a.txt");
}

#[test]
fn a_name_that_cannot_be_used_changes_nothing() {
    let test = Test::new();
    test.tag("red", &[]);
    let list =
        List { id: ListId::NEW, kind: ListKind::Tag, name: " RED ".into(), look: TagLook::default(), search: None };
    assert_eq!(done(test.organise.save_list(list, Vec::new())), Err("name_taken"));
    assert_eq!(test.organise.now().lists.len(), 1);
    assert_eq!(done(test.organise.save_note(test.root.join("nothing"), "x".into())), Err("not_found"));
}

#[test]
fn tags_follow_our_own_moves_and_their_undo() {
    let test = Test::new();
    let file = test.file("a.txt");
    test.tag("red", &[&file]);
    let run = |task| {
        let job = test.operations.start(task).unwrap();
        let mut last = None;
        while let Some(event) = job.next_blocking() {
            if let Event::Finished(summary) = &event {
                assert_eq!((summary.done, summary.failed, summary.problem), (1, 0, None));
                // The marks are right before the end is told.
                last = Some(test.organise.now());
            }
        }
        last.unwrap()
    };
    fs::create_dir(test.root.join("in")).unwrap();
    let now = run(Task::Move { items: vec![file.clone()], to: test.root.join("in") });
    let moved = test.root.join("in").join("a.txt");
    assert!(now.of(&moved).is_some() && now.of(&file).is_none());
    let now = run(Task::Rename { item: test.root.join("in"), name: "out".into() });
    assert!(now.of(&test.root.join("out").join("a.txt")).is_some());
    run(Task::Undo(None));
    let now = run(Task::Undo(None));
    assert!(now.of(&file).is_some() && now.of(&moved).is_none());
}

#[test]
fn tags_follow_what_other_programs_do_on_the_same_drive() {
    let test = Test::new();
    let (a, b) = (test.file("a.txt"), test.file("b.txt"));
    test.tag("red", &[&a]);
    test.tag("blue", &[&b]);
    // Two files swap their names.
    let aside = test.root.join("x");
    fs::rename(&a, &aside).unwrap();
    fs::rename(&b, &a).unwrap();
    fs::rename(&aside, &b).unwrap();
    test.look_at_the_disk();
    assert_eq!((test.tags(&a), test.tags(&b)), (vec!["blue".to_string()], vec!["red".to_string()]));
    // Moved to another folder.
    let far = test.root.join("far");
    fs::create_dir(&far).unwrap();
    fs::rename(&a, far.join("c.txt")).unwrap();
    test.look_at_the_disk();
    assert_eq!(test.tags(&far.join("c.txt")), ["blue"]);
    // Many programs save like this.
    fs::write(&aside, "new text").unwrap();
    fs::rename(&aside, &b).unwrap();
    test.look_at_the_disk();
    assert_eq!(test.tags(&b), ["red"]);
}

#[test]
fn the_tag_of_a_deleted_file_waits_and_does_not_jump_to_another_tagged_one() {
    let test = Test::new();
    let (a, b) = (test.file("a.txt"), test.file("b.txt"));
    let red = test.tag("red", &[&a]);
    test.tag("blue", &[&b]);
    fs::remove_file(&a).unwrap();
    test.look_at_the_disk();
    assert_eq!((test.organise.now().items_of(red).count(), test.organise.now().marked.len()), (0, 2));
    fs::rename(&b, &a).unwrap();
    test.look_at_the_disk();
    assert_eq!(test.tags(&a), ["blue"]);
    fs::rename(&a, &b).unwrap();
    test.file("a.txt");
    test.look_at_the_disk();
    assert_eq!((test.tags(&a), test.tags(&b)), (vec!["red".to_string()], vec!["blue".to_string()]));
}

#[test]
fn a_drive_that_is_away_changes_nothing() {
    let gone = Marked {
        id: MarkId(1),
        path: r"\\?\Volume{00000000-0000-0000-0000-000000000000}\a.txt".into(),
        kind: backend_core::items::ItemKind::File,
        identity: None,
        is_gone: false,
        note: String::new(),
        lists: Vec::new(),
    };
    assert_eq!(locate(&gone, &HashMap::new()), gone);
}

#[test]
fn a_list_opens_like_a_folder_and_stays_current() {
    let test = Test::new();
    fs::create_dir(test.root.join("in")).unwrap();
    let (a, b) = (test.file("a.txt"), test.file(r"in\a.txt"));
    let red = test.tag("red", &[&a]);
    let shared = Shared::new(&test.root.join("data"));
    let search = Search::new(&shared, Git::new(&shared.data));
    let files = Files::new(&search, &Archives::new(&shared.data));
    let (rows, _folder) = test.organise.open(Listed::Saved(red), Look::default(), None, &files, &search).unwrap();
    let next = |wanted: usize| loop {
        match rows.next_blocking().unwrap() {
            FolderEvent::Rows(rows) if !rows.is_loading && rows.items.len() == wanted => return rows,
            FolderEvent::Rows(_) => {}
            other => panic!("not expected: {other:?}"),
        }
    };
    assert_eq!(next(1).bin[0].path, a);
    done(test.organise.mark(vec![b.clone()], red, true)).unwrap();
    // Two files with one name are two rows.
    let both: Vec<_> = next(2).bin.iter().map(|place| place.path.clone()).collect();
    assert_eq!(both, [a.clone(), b]);
    done(test.organise.mark(vec![a], red, false)).unwrap();
    next(1);
    done(test.organise.remove_list(red)).unwrap();
    loop {
        if let FolderEvent::Failed { code, .. } = rows.next_blocking().unwrap() {
            break assert_eq!(code, "list_removed");
        }
    }
}

#[test]
fn tags_follow_a_batch_rename_rules_and_a_new_folder() {
    let test = Test::new();
    let (a, b, c) = (test.file("a.txt"), test.file("b.txt"), test.file("c.txt"));
    test.tag("red", &[&a]);
    test.tag("blue", &[&b]);
    let run = |task| {
        let mut left = 1;
        let job = test.operations.start(task).unwrap();
        while let Some(event) = job.next_blocking() {
            if let Event::Finished(summary) = &event {
                left = summary.failed + usize::from(summary.problem.is_some());
            }
        }
        assert_eq!(left, 0);
        (test.tags(&a), test.tags(&b), test.tags(&c))
    };
    let (red, blue, none) = (vec!["red".to_string()], vec!["blue".to_string()], Vec::new());
    // Two files swap their names, which needs a third name for a moment.
    let swap = [(a.clone(), "b.txt".to_owned()), (b.clone(), "a.txt".to_owned()), (c.clone(), "d.txt".to_owned())];
    assert_eq!(run(Task::RenameMany(swap.to_vec())), (blue.clone(), red.clone(), none.clone()));
    assert_eq!(run(Task::Undo(None)), (red.clone(), blue.clone(), none.clone()));

    let sorted = test.root.join("sorted").join("a.txt");
    assert_eq!(run(Task::Sort(vec![(a.clone(), sorted.clone())])).0, none);
    assert_eq!(test.tags(&sorted), red);
    run(Task::Undo(None));

    run(Task::Gather { items: vec![a.clone(), b.clone()], name: "both".into() });
    assert_eq!((test.tags(&test.root.join("both/a.txt")), test.tags(&test.root.join("both/b.txt"))), (red, blue));
}
