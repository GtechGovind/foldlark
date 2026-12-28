//! Listing, sorting, grouping and following real folders.

use super::*;
use backend_core::items::{ItemKind, Kind, SortBy};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

/// A folder of its own for each test, removed afterwards.
pub(super) struct TestFolder(pub PathBuf);

impl TestFolder {
    pub fn new(files: &[&str]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("engine-files-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let folder = Self(std::env::temp_dir().join(name));
        fs::create_dir(&folder.0).unwrap();
        files.iter().for_each(|name| folder.file(name));
        folder
    }

    fn file(&self, name: &str) {
        fs::write(self.0.join(name), "test").unwrap();
    }

    fn open(&self, look: Look) -> (Running<FolderEvent>, OpenFolder) {
        Files::new(&Archives::new(&self.0)).open(&Place::Folder(self.0.clone()), look, None).unwrap()
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        // One test removes the folder itself.
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Waits for rows that fit, and checks on the way that no rows point past their items.
fn rows_when(running: &Running<FolderEvent>, fits: impl Fn(&Rows) -> bool) -> Rows {
    loop {
        match running.next_blocking() {
            Some(FolderEvent::Rows(rows)) => {
                assert!(rows.visible.iter().all(|&row| row < rows.items.len()));
                if fits(&rows) {
                    return rows;
                }
            }
            other => panic!("no such rows came: {other:?}"),
        }
    }
}

fn names(rows: &Rows) -> Vec<&str> {
    rows.visible.iter().map(|&row| rows.items[row].name.as_str()).collect()
}

fn filter(text: &str) -> Look {
    Look { filter: text.into(), ..Look::default() }
}

#[test]
fn rows_come_sorted_and_follow_the_asked_order() {
    let folder = TestFolder::new(&["b10.txt", "b2.txt", "a.zip"]);
    let (running, open) = folder.open(Look::default());
    assert_eq!(names(&rows_when(&running, |rows| !rows.is_loading)), ["a.zip", "b2.txt", "b10.txt"]);
    open.look(Look {
        order: SortOrder { by: SortBy::Type, descending: true, ..SortOrder::default() },
        ..Look::default()
    });
    let rows = rows_when(&running, |_| true);
    assert_eq!(names(&rows), ["a.zip", "b2.txt", "b10.txt"]);
    assert!(rows.places.is_none());
}

#[test]
fn changes_elsewhere_appear_and_say_where_items_went() {
    let folder = TestFolder::new(&["keep.txt", "gone.txt", "old.txt"]);
    let (running, _open) = folder.open(Look::default());
    let before = rows_when(&running, |rows| !rows.is_loading);
    let place = |rows: &Rows, name: &str| rows.items.iter().position(|item| item.name == name);
    let (keep, old) = (place(&before, "keep.txt").unwrap(), place(&before, "old.txt").unwrap());

    fs::rename(folder.0.join("old.txt"), folder.0.join("new.txt")).unwrap();
    let after = rows_when(&running, |rows| names(rows).contains(&"new.txt"));
    assert_eq!(after.places.as_ref().unwrap()[old], place(&after, "new.txt"));

    fs::remove_file(folder.0.join("gone.txt")).unwrap();
    let after = rows_when(&running, |rows| rows.items.len() == 2);
    assert_eq!(after.places.as_ref().unwrap()[keep], place(&after, "keep.txt"));

    folder.file("added.txt");
    let after = rows_when(&running, |rows| rows.items.len() == 3);
    assert_eq!(names(&after), ["added.txt", "keep.txt", "new.txt"]);
}

#[test]
fn another_file_under_the_same_name_is_a_new_item() {
    let folder = TestFolder::new(&["same.txt", "saved.txt", "other.txt"]);
    let (running, _open) = folder.open(Look::default());
    let before = rows_when(&running, |rows| !rows.is_loading);
    let place = |rows: &Rows, name: &str| rows.items.iter().position(|item| item.name == name).unwrap();

    // Written to, it is still the same file.
    fs::write(folder.0.join("saved.txt"), "longer than before").unwrap();
    let written = rows_when(&running, |rows| rows.items[place(rows, "saved.txt")].size > 4);
    assert_eq!(written.places.as_ref().unwrap()[place(&before, "saved.txt")], Some(place(&written, "saved.txt")));

    fs::rename(folder.0.join("same.txt"), folder.0.join("other.txt")).unwrap();
    folder.file("same.txt");
    let after = rows_when(&running, |rows| rows.items.len() == 3 && rows.places.is_some());
    let old = after.places.as_ref().unwrap()[place(&written, "same.txt")];
    assert_ne!(old, Some(place(&after, "same.txt")));
}

#[test]
fn a_half_typed_filter_keeps_the_last_good_rows() {
    let folder = TestFolder::new(&["cat.jpg", "dog.jpg", "cat.txt"]);
    let (running, open) = folder.open(filter("*.jpg"));
    let rows = rows_when(&running, |rows| !rows.is_loading);
    assert_eq!((names(&rows), rows.filtered_out), (vec!["cat.jpg", "dog.jpg"], 1));
    open.look(filter("/c("));
    let rows = rows_when(&running, |_| true);
    assert!(rows.is_filter_bad);
    assert_eq!(names(&rows), ["cat.jpg", "dog.jpg"]);
    open.look(filter("/c(at)/"));
    let rows = rows_when(&running, |rows| !rows.is_filter_bad);
    assert_eq!(names(&rows), ["cat.jpg", "cat.txt"]);
}

#[test]
fn listing_again_never_shows_an_item_twice() {
    let folder = TestFolder::new(&["a.txt", "b.txt"]);
    let (running, open) = folder.open(Look::default());
    rows_when(&running, |rows| !rows.is_loading);
    open.refresh();
    let rows = rows_when(&running, |rows| rows.places.is_some());
    assert_eq!(names(&rows), ["a.txt", "b.txt"]);
    assert_eq!(rows.places.unwrap(), [Some(0), Some(1)]);
}

#[test]
fn a_missing_and_a_deleted_folder_both_say_so() {
    let folder = TestFolder::new(&[]);
    let (running, _open) = folder.open(Look::default());
    assert!(rows_when(&running, |rows| !rows.is_loading).items.is_empty());
    fs::remove_dir(&folder.0).unwrap();
    let gone = |event| match event {
        Some(FolderEvent::Failed { code: "not_found", above }) => above.as_deref() == folder.0.parent(),
        _ => false,
    };
    assert!(gone(running.next_blocking()));
    let (running, _open) = folder.open(Look::default());
    assert!(gone(running.next_blocking()));
}

#[test]
fn a_folder_that_can_no_longer_be_followed_stays_on_screen() {
    let folder = TestFolder::new(&["a.txt"]);
    let (running, open) = folder.open(Look::default());
    rows_when(&running, |rows| !rows.is_loading);
    folder.file("b.txt");
    open.send(Message::WatchEnded("network"));
    assert_eq!(names(&rows_when(&running, |rows| rows.items.len() == 2)), ["a.txt", "b.txt"]);
    while let Some(event) = running.next_blocking() {
        match event {
            FolderEvent::View(_) | FolderEvent::Rows(_) => {}
            FolderEvent::NotWatched => return,
            FolderEvent::Failed { code, .. } => panic!("{code}"),
        }
    }
    panic!("the folder closed");
}

#[test]
fn the_day_starts_at_midnight_on_the_users_clock() {
    let midnight = start_of_today().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
    let offset = clock_offset();
    assert_eq!((midnight + offset) % DAY as i64, 0);
    assert!((-11 * 3600..=13 * 3600).contains(&offset));
}

#[test]
fn closing_the_folder_ends_its_thread() {
    let folder = TestFolder::new(&["a.txt"]);
    let (running, open) = folder.open(Look::default());
    rows_when(&running, |rows| !rows.is_loading);
    drop(open);
    let started = Instant::now();
    assert!(running.next_blocking().is_none());
    assert!(started.elapsed() < Duration::from_millis(50));
}

#[test]
fn leaving_a_large_folder_while_it_is_read_stops_the_work() {
    let names: Vec<_> = (0..4000).map(|number| format!("{number}.txt")).collect();
    let folder = TestFolder::new(&names.iter().map(String::as_str).collect::<Vec<_>>());
    // At the start, soon after it, and with the first rows on the screen.
    for wait in [0, 2, 10] {
        let leave = || {
            let (running, open) = folder.open(Look::default());
            std::thread::sleep(Duration::from_millis(wait));
            let started = Instant::now();
            drop(running);
            // Its end of this goes away with the thread.
            while open.0.send(Message::StopReading).is_ok() {
                std::thread::sleep(Duration::from_millis(1));
            }
            started.elapsed()
        };
        // On a busy PC a thread may wait for its turn, so one good try of a few is enough.
        let best = (0..8).map(|_| leave()).min().unwrap();
        assert!(best < Duration::from_millis(50), "{best:?} after {wait} ms");
    }
}

#[test]
fn deleted_items_with_the_same_name_stay_apart() {
    let item = |size| Item {
        name: "same.txt".into(),
        kind: ItemKind::File,
        size,
        modified: None,
        hidden: false,
        system: false,
        cloud_only: false,
    };
    let place = |name: &str| InBin { path: name.into(), original: "C:/same.txt".into() };
    let running = Running::start("test", move |events, cancel| {
        let rows = Rows {
            items: Arc::new(vec![item(1), item(2)]),
            bin: Arc::new(vec![place("one"), place("two")]),
            ..Rows::default()
        };
        let mut folder = Folder {
            archives: Archives::new(Path::new("")),
            place: Place::RecycleBin,
            gather: None,
            look: Look::default(),
            rows,
            sorted: Vec::new(),
            ranks: Vec::new(),
            filter: Filter::default(),
            waiting: VecDeque::new(),
            cost: Arc::default(),
            messages: mpsc::channel().1,
            ask: mpsc::channel().0,
            events,
            cancel,
            views: None,
            is_view_found: false,
            is_listed: true,
            numbers: HashMap::new(),
            reading: Reading::default(),
            moved: None,
        };
        folder.replace_gathered(vec![item(3), item(2)], vec![place("three"), place("two")]);
    })
    .unwrap();
    let rows = rows_when(&running, |_| true);
    assert_eq!(rows.items.iter().map(|item| item.size).collect::<Vec<_>>(), [2, 3]);
    assert_eq!(*rows.bin, [place("two"), place("three")]);
    assert_eq!(rows.places.unwrap(), [None, Some(0)]);
}

#[test]
fn a_folder_can_be_divided_and_its_groups_folded() {
    let folder = TestFolder::new(&["b.txt", "file10.jpg", "file2.jpg", "a.txt"]);
    let (events, open) = folder.open(Look::default());
    rows_when(&events, |rows| !rows.is_loading);
    let image = Common::Kind(Kind::Image);
    let look = Look { group: Some(SortBy::Type), ..Look::default() };
    open.look(look.clone());
    let rows = rows_when(&events, |rows| rows.groups.len() == 2);
    assert_eq!(names(&rows), ["file2.jpg", "file10.jpg", "a.txt", "b.txt"]);
    open.look(Look { folded: vec![image.clone()], ..look });
    let rows = rows_when(&events, |rows| rows.groups.iter().any(|group| group.is_folded));
    assert_eq!((names(&rows), &rows.groups[0].common, rows.groups[0].items), (vec!["a.txt", "b.txt"], &image, 2));
    // Changes on the disk do not unfold it.
    folder.file("c.txt");
    folder.file("file3.jpg");
    let rows = rows_when(&events, |rows| rows.items.len() == 6);
    assert_eq!((names(&rows), rows.groups[0].items), (vec!["a.txt", "b.txt", "c.txt"], 3));
}
