use std::{
    fs::{self, File},
    time::Instant,
};

use super::*;
use crate::{archives::Archives, files::Rows};
use backend_core::{
    items::{Age, Common, SortBy, SortOrder, taken_at},
    settings::Settings,
};

struct Test {
    root: PathBuf,
    photos: Photos,
}

impl Test {
    fn new() -> Self {
        let root = crate::free_folder::free_folder("photos");
        fs::create_dir_all(root.join("one")).unwrap();
        fs::create_dir_all(root.join("two")).unwrap();
        let shared = Shared::new(&root.join("data"));
        Self { photos: Photos::new(&shared, &Files::new(&Archives::new(&shared.data))), root }
    }

    fn file(&self, name: &str) {
        let path = self.root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, name).unwrap();
    }

    fn open(&self) -> (Running<FolderEvent>, OpenFolder) {
        let order = SortOrder { by: SortBy::Date, descending: true, then: None, folders_first: false };
        let look = Look { order, group: Some(SortBy::Date), ..Look::default() };
        let folders = ["one", "two", r"one\inside"].map(|name| self.root.join(name));
        self.photos.open(folders.into(), look).unwrap()
    }
}

impl Drop for Test {
    fn drop(&mut self) {
        // A thread that just ended may hold the database a moment longer.
        for _ in 0..100 {
            if fs::remove_dir_all(&self.root).is_ok() || !self.root.exists() {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
}

fn rows_when(running: &Running<FolderEvent>, fits: impl Fn(&Rows) -> bool) -> Rows {
    loop {
        match running.next_blocking() {
            Some(FolderEvent::Rows(rows)) if fits(&rows) => return rows,
            Some(FolderEvent::Rows(_)) => {}
            other => panic!("no such rows came: {other:?}"),
        }
    }
}

fn names(rows: &Rows) -> Vec<&str> {
    rows.visible.iter().map(|&row| rows.items[row].name.as_str()).collect()
}

#[test]
fn photos_of_all_folders_come_by_month_and_those_without_a_date_last() {
    let test = Test::new();
    for name in [
        r"one\IMG_20190305_101112.jpg",
        r"one\inside\IMG_20190320_101112.jpg",
        r"two\deep\2018-07-04 Beach\a.jpg",
        r"two\old.jpg",
        r"two\text.txt",
    ] {
        test.file(name);
    }
    let (running, _open) = test.open();
    let rows = rows_when(&running, |rows| !rows.is_loading);
    assert_eq!(names(&rows), ["IMG_20190320_101112.jpg", "IMG_20190305_101112.jpg", "a.jpg", "old.jpg"]);
    // The time of the camera's clock is what the app shows.
    let shown = rows.items[rows.visible[1]].modified.unwrap().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
    assert_eq!(Some(shown + clock_offset()), taken_at(2019, 3, 5, 10, 11, 12));
    let groups: Vec<_> = rows.groups.iter().map(|group| group.common.clone()).collect();
    assert_eq!(groups, [Age::MonthOf(2019, 3), Age::MonthOf(2018, 7), Age::Unknown].map(Common::Age));
}

#[test]
fn those_that_only_windows_can_read_come_last() {
    let test = Test::new();
    fs::write(test.root.join(r"one\a.png"), b"\x89PNG\r\n\x1a\n").unwrap();
    for name in [r"one\b.png", r"one\c.jpg"] {
        test.file(name);
    }
    let came = std::cell::RefCell::new(Vec::new());
    let mut on_batch = |items: Vec<Item>, _: Vec<InBin>| {
        came.borrow_mut().push(items.into_iter().map(|item| item.name).collect::<Vec<_>>());
    };
    gather(&test.photos.0, &[test.root.join("one")], &Cancel::default(), &mut on_batch).unwrap();
    let mut came = came.into_inner();
    came[0].sort();
    assert_eq!(came, [vec!["b.png", "c.jpg"], vec!["a.png"]]);
}

#[test]
fn new_photos_appear_deep_inside_and_the_threads_end() {
    let test = Test::new();
    test.file(r"one\a.jpg");
    let (running, open) = test.open();
    rows_when(&running, |rows| !rows.is_loading && rows.items.len() == 1);
    test.file(r"two\deep\deeper\b.jpg");
    rows_when(&running, |rows| !rows.is_loading && rows.items.len() == 2);
    drop(open);
    drop(running);
    // Windows keeps a watched folder from being removed, so this shows that nobody watches any more.
    let end = Instant::now() + Duration::from_secs(10);
    while fs::remove_dir_all(test.root.join("two")).is_err() {
        assert!(Instant::now() < end, "still watched");
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_date_is_read_once_and_forgotten_with_its_photo() {
    let test = Test::new();
    test.file(r"one\a.jpg");
    let known = || test.photos.0.with_store(|store| store.photo_dates().unwrap().rest()).unwrap();
    let read = || {
        let (running, _open) = test.open();
        rows_when(&running, |rows| !rows.is_loading)
    };
    read();
    let path = test.root.join(r"one\a.jpg");
    assert_eq!(known(), std::slice::from_ref(&path));
    // What is saved is used, as long as the file looks the same.
    let found = path.metadata().unwrap();
    let taken = taken_at(2001, 2, 3, 4, 5, 6);
    let saved = PhotoDate { path: path.clone(), size: found.len(), modified: found.modified().ok(), taken };
    test.photos.0.with_store(|store| store.save_photo_dates(&[saved]).unwrap()).unwrap();
    assert!(read().items[0].modified.is_some());
    File::options().write(true).open(&path).unwrap().set_modified(UNIX_EPOCH).unwrap();
    assert!(read().items[0].modified.is_none());
    fs::remove_file(&path).unwrap();
    read();
    assert!(known().is_empty());
}

#[test]
fn the_folders_are_those_the_user_chose() {
    let test = Test::new();
    let settings = SettingsStore::new(&test.photos.0);
    assert_eq!(test.photos.folders(&settings).len(), 1, "Windows has a folder for pictures");
    assert_eq!(test.photos.import_folder(&settings), test.photos.folders(&settings).pop());
    let chosen = |now: &mut Settings| now.photo_folders = vec![r"D:\A".into(), r"E:\B".into()];
    settings.change(chosen).unwrap();
    assert_eq!(test.photos.import_folder(&settings), Some(r"D:\A".into()));
    settings.change(|now| now.import_folder = r"F:\New".into()).unwrap();
    assert_eq!(test.photos.import_folder(&settings), Some(r"F:\New".into()));
    // Photos on a server would all have to come here first.
    let far = r"\\.\@nas\photos";
    let chosen = |now: &mut Settings| (now.photo_folders, now.import_folder) = (vec![far.into()], far.into());
    settings.change(chosen).unwrap();
    assert!(!test.photos.folders(&settings).contains(&far.into()));
    assert_ne!(test.photos.import_folder(&settings), Some(far.into()));
}

#[test]
fn folders_that_are_away_say_so_and_deleted_photos_are_no_photos() {
    let test = Test::new();
    test.file(r"one\$RECYCLE.BIN\a.jpg");
    test.file(r"one\.thumbnails\b.jpg");
    test.file(r"one\c.jpg");
    let (running, open) = test.open();
    assert_eq!(names(&rows_when(&running, |rows| !rows.is_loading)), ["c.jpg"]);
    drop((running, open));
    let (running, open) = test.photos.open(vec![test.root.join(r"one\.thumbnails")], Look::default()).unwrap();
    assert_eq!(names(&rows_when(&running, |rows| !rows.is_loading)), ["b.jpg"]);
    drop((running, open));
    let (running, _open) = test.photos.open(vec![test.root.join("gone")], Look::default()).unwrap();
    assert!(matches!(running.next_blocking(), Some(FolderEvent::Failed { code: "not_found", .. })));
}

/// Makes many files, so it runs only by hand: `cargo test --release many_photos -- --ignored --nocapture`.
#[test]
#[ignore]
fn many_photos_are_there_soon() {
    let test = Test::new();
    for number in 0..100_000 {
        let folder = test.root.join("one").join((number / 1000).to_string());
        if number % 1000 == 0 {
            fs::create_dir(&folder).unwrap();
        }
        // The start of a photo without a date. Windows is asked about other kinds, which takes much longer.
        fs::write(folder.join(format!("{number}.jpg")), [0xff, 0xd8, 0xff, 0xd9]).unwrap();
    }
    for part in ["new", "known"] {
        let start = Instant::now();
        let (running, _open) = test.open();
        rows_when(&running, |rows| !rows.visible.is_empty());
        let first = start.elapsed();
        rows_when(&running, |rows| !rows.is_loading && rows.items.len() == 100_000);
        println!("{part}: first after {first:?}, all after {:?}", start.elapsed());
    }
}
