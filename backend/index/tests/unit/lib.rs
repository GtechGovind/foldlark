//! Tests of the parts together, on small folders of their own under the system temp folder.

use std::{
    fs::{self, File},
    os::windows::fs::{FileExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{
        RwLock,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use backend_core::search::Words;

use crate::{
    Index,
    drive::MOST_WAITING,
    drive::journal::Position,
    drive::list::{CLOSED, FOLDER, HIDDEN, ListError, list_folder},
    drive::refresh::Refresh,
    forget,
    live::search_folder,
    names::snapshot::{self, Known, SnapshotError},
    names::{Names, ROOT},
    saved_size,
};

/// A new folder that is removed when the test ends.
struct TestFolder(PathBuf);

impl TestFolder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("index-{name}-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    fn file(&self, path: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "text").unwrap();
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// For a PC that is busy with other things. Only what never comes takes this long.
const PATIENCE: Duration = Duration::from_secs(300);

fn scan(root: &Path, names: &RwLock<Names>) {
    let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build().unwrap();
    let refresh = Refresh {
        names,
        pool: Some(&pool),
        skipped: &AtomicUsize::new(0),
        stopped: &|| false,
        seen: None,
        files: None,
    };
    refresh.folder(ROOT, root.into(), true).unwrap();
}

fn paths(names: &Names) -> Vec<PathBuf> {
    let mut all = Vec::new();
    let mut waiting = vec![ROOT];
    while let Some(folder) = waiting.pop() {
        for id in names.children(folder) {
            all.push(names.path(id, Path::new("")));
            if names.is_folder(id) {
                waiting.push(id);
            }
        }
    }
    all.sort();
    all
}

#[test]
fn a_scan_finds_long_paths_and_odd_names_and_a_second_scan_corrects() {
    let folder = TestFolder::new("scan");
    folder.file("Größe.txt");
    folder.file("a\\b\\c.txt");
    let long = format!(r"\\?\{}\{}\{}", folder.0.display(), "x".repeat(200), "y".repeat(200));
    fs::create_dir_all(&long).unwrap();
    fs::write(format!(r"{long}\deep. "), "1").unwrap();

    let names = RwLock::new(Names::new());
    scan(&folder.0, &names);
    let deep = Path::new(&"x".repeat(200)).join("y".repeat(200)).join("deep. ");
    assert_eq!(names.read().unwrap().count(), 7);
    assert!(names.read().unwrap().find(&deep).is_some());
    // Windows may write the date of a new file into its folder a moment later. After that a scan changes nothing.
    let changes_nothing = || {
        std::thread::sleep(Duration::from_millis(20));
        let before = names.read().unwrap().changes;
        scan(&folder.0, &names);
        names.read().unwrap().changes == before
    };
    assert!((0..50).any(|_| changes_nothing()), "every scan finds changes on a disk at rest");

    fs::remove_dir_all(folder.0.join("a")).unwrap();
    folder.file("new\\one.txt");
    fs::write(folder.0.join("Größe.txt"), "longer text").unwrap();
    scan(&folder.0, &names);
    let fresh = RwLock::new(Names::new());
    scan(&folder.0, &fresh);
    let (names, fresh) = (names.into_inner().unwrap(), fresh.into_inner().unwrap());
    assert_eq!(paths(&names), paths(&fresh));
    assert_eq!(names.item(names.find(Path::new("größe.TXT")).unwrap()).size, 11);
    // The long folder needs the long form to be removed.
    fs::remove_dir_all(format!(r"\\?\{}", folder.0.display())).unwrap();
}

/// A disk that is changed while it is read may list a name twice.
#[test]
fn a_name_that_was_added_twice_is_corrected() {
    let folder = TestFolder::new("twice");
    folder.file("one.txt");
    let names = RwLock::new(Names::new());
    scan(&folder.0, &names);
    let entry = list_folder(&folder.0).unwrap().remove(0);
    names.write().unwrap().add(ROOT, &entry).unwrap();
    scan(&folder.0, &names);
    assert_eq!(names.read().unwrap().count(), 1);
}

#[test]
fn changes_that_were_lost_are_found_by_another_look() {
    let folder = TestFolder::new("rescan");
    folder.file("disk\\deep\\one.txt");
    let index = Index::new(&folder.0.join("saved"));
    index.add_drive(&folder.0.join("disk")).unwrap();
    let wait_for = |right: &dyn Fn() -> bool| {
        let started = Instant::now();
        while !right() {
            assert!(started.elapsed() < PATIENCE);
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let has = |names: usize| index.status()[0].names == names && !index.status()[0].scanning;
    wait_for(&|| has(2));
    let drive = index.drives.read().unwrap()[0].clone();
    drive.want();
    // As if so much waited already that the reports of these two are dropped.
    drive.waiting.fetch_add(MOST_WAITING + 1, Ordering::Relaxed);
    folder.file("disk\\deep\\new\\two.txt");
    wait_for(&|| has(4));
    drive.applied(MOST_WAITING + 1);
    // The late reports may start one more look, which must find the same.
    wait_for(&|| !index.is_behind() && has(4));
}

#[test]
fn a_file_that_grows_is_looked_at_alone_and_new_folders_are_read_completely() {
    let folder = TestFolder::new("grows");
    folder.file("disk\\log.txt");
    let index = Index::new(&folder.0.join("saved"));
    index.add_drive(&folder.0.join("disk")).unwrap();
    let size = |path: &str| {
        let drive = index.drives.read().unwrap()[0].clone();
        let names = drive.names.read().unwrap();
        names.find(Path::new(path)).map(|id| names.item(id).size)
    };
    let wait_for = |path: &str, wanted: u64| {
        let started = Instant::now();
        while size(path) != Some(wanted) {
            assert!(started.elapsed() < PATIENCE, "{path}: {:?}", size(path));
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    wait_for("log.txt", 4);
    // Unseen changes wait longer, until someone searches.
    let words = Words::parse("log").unwrap();
    let search = || _ = index.search(&words, &crate::Scope::Everywhere, 1, &|| false);
    fs::write(folder.0.join("disk\\log.txt"), "longer").unwrap();
    let started = Instant::now();
    while !index.is_behind() {
        assert!(started.elapsed() < PATIENCE);
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(size("log.txt"), Some(4));
    search();
    wait_for("log.txt", 6);
    // A place that is asked about by hand is counted like any other change.
    index.check(&folder.0.join("disk\\log.txt"));
    while index.is_behind() {
        assert!(started.elapsed() < PATIENCE);
        std::thread::sleep(Duration::from_millis(10));
    }
    fs::write(folder.0.join("disk\\log.txt"), "longer text").unwrap();
    wait_for("log.txt", 11);
    // Made elsewhere and moved in, so Windows tells about the top folder only.
    folder.file("made\\a\\b\\deep.txt");
    folder.file("made\\c\\other.txt");
    fs::rename(folder.0.join("made"), folder.0.join("disk\\made")).unwrap();
    wait_for("made\\a\\b\\deep.txt", 4);
    wait_for("made\\c\\other.txt", 4);
}

#[test]
fn closing_ends_the_threads_and_a_drive_that_is_left_out_leaves_nothing_behind() {
    let folder = TestFolder::new("close");
    folder.file("disk\\one.txt");
    let (disk, saved) = (folder.0.join("disk"), folder.0.join("saved"));
    let index = Index::new(&saved);
    index.add_drive(&disk).unwrap();
    let started = Instant::now();
    while index.status()[0].names == 0 || index.status()[0].saved == 0 {
        assert!(started.elapsed() < PATIENCE);
        std::thread::sleep(Duration::from_millis(10));
    }
    let status = &index.status()[0];
    assert!(status.memory > 0 && status.updated.is_some());
    assert_eq!(status.saved, saved_size(&saved));
    index.close();
    assert!(!index.status()[0].followed);
    assert!(index.workers.is_idle());

    index.add_drive(&disk).unwrap();
    index.leave_out(&disk);
    assert_eq!((index.status()[0].names, saved_size(&saved)), (0, 0));
    drop(index);
    forget(&saved).unwrap();
    assert!(!saved.exists());
}

/// Every Windows has these two, so the test needs no admin rights and no other program.
#[test]
fn links_are_not_entered_and_forbidden_folders_are_counted() {
    let drive = PathBuf::from(std::env::var("SystemDrive").unwrap() + "\\");
    let entries = list_folder(&drive).unwrap();
    let link = entries.iter().find(|entry| entry.name == "Documents and Settings").unwrap();
    assert_eq!(link.flags & (FOLDER | CLOSED), FOLDER | CLOSED);
    let real = entries.iter().find(|entry| entry.name.eq_ignore_ascii_case("Windows")).unwrap();
    assert_eq!(real.flags & (FOLDER | CLOSED), FOLDER);

    let (names, skipped) = (RwLock::new(Names::new()), AtomicUsize::new(0));
    let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
    let refresh =
        Refresh { names: &names, pool: Some(&pool), skipped: &skipped, stopped: &|| false, seen: None, files: None };
    let result = refresh.folder(ROOT, drive.join("System Volume Information"), true);
    assert_eq!((result, skipped.into_inner()), (Err(ListError::Denied), 1));
}

#[test]
fn a_missing_folder_says_so() {
    let folder = TestFolder::new("missing");
    assert_eq!(list_folder(&folder.0.join("nothing")).err(), Some(ListError::Missing));
}

#[test]
fn a_saved_copy_comes_back_and_damage_is_noticed() {
    let folder = TestFolder::new("snapshot");
    for path in ["a\\ReadMe.txt", "a\\ẞ odd.txt", "b\\İ.txt"] {
        folder.file(path);
    }
    let names = RwLock::new(Names::new());
    scan(&folder.0, &names);
    let names = names.into_inner().unwrap();
    let saved = folder.0.join("saved.names");
    let known = Known { until: Position { list: 7, next: 1 << 40 }, scanned: 5 };
    snapshot::save(&names, None, &saved).unwrap();
    assert_eq!(snapshot::load(&saved).unwrap_or_else(|error| panic!("{error:?}")).1, None);
    snapshot::save(&names, Some(known), &saved).unwrap();
    let (loaded, loaded_known) = snapshot::load(&saved).unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(loaded_known, Some(known));
    assert_eq!(paths(&loaded), paths(&names));

    let good = fs::read(&saved).unwrap();
    let refused = |bytes: &[u8]| {
        fs::write(&saved, bytes).unwrap();
        snapshot::load(&saved).err()
    };
    for at in (0..good.len()).step_by(7) {
        let mut bad = good.clone();
        bad[at] ^= 0x10;
        let error = refused(&bad);
        let expected = if (8..16).contains(&at) { SnapshotError::OldVersion } else { SnapshotError::Damaged };
        assert_eq!(error, Some(expected), "byte {at}");
    }
    assert_eq!(refused(&good[..good.len() - 1]), Some(SnapshotError::Damaged));
    assert_eq!(refused(&good[..20]), Some(SnapshotError::Damaged));
    assert_eq!(refused(&[]), Some(SnapshotError::Damaged));

    // A save that did not finish leaves the older copy alone.
    fs::write(&saved, &good).unwrap();
    File::create(saved.with_extension("new")).unwrap().seek_write(&good[..30], 0).unwrap();
    assert!(snapshot::load(&saved).is_ok());
}

#[test]
fn a_live_search_finds_the_same_and_can_be_stopped() {
    let folder = TestFolder::new("live");
    folder.file("Annual Report.txt");
    folder.file("deep\\er\\REPORT.txt");
    folder.file("deep\\other.txt");
    let words = Words::parse("report").unwrap();
    let mut found = Vec::new();
    let total = search_folder(&folder.0, &words, &|| false, &mut |batch| found.extend(batch)).unwrap();
    found.sort_by_key(|result| std::cmp::Reverse(result.rank));
    assert_eq!(total, Some(2));
    assert_eq!(found[0].path, folder.0.join("deep\\er\\REPORT.txt"));
    assert_eq!(found[1].item.name, "Annual Report.txt");

    let only = |typed| {
        let mut names = Vec::new();
        let mut add = |batch: Vec<crate::Found>| names.extend(batch.into_iter().map(|found| found.item.name));
        search_folder(&folder.0, &Words::parse(typed).unwrap(), &|| false, &mut add).unwrap();
        names.sort();
        names
    };
    assert_eq!(only("report type:folder"), [""; 0]);
    assert_eq!(only("type:folder"), ["deep", "er"]);
    assert_eq!(only("type:txt size:<1kb o"), ["Annual Report.txt", "REPORT.txt", "other.txt"]);

    let hidden = folder.0.join("Report of today.txt");
    File::options().create_new(true).write(true).attributes(u32::from(HIDDEN)).open(&hidden).unwrap();
    let mut found = Vec::new();
    search_folder(&folder.0, &Words::parse("repo").unwrap(), &|| false, &mut |batch| found.extend(batch)).unwrap();
    let last = found.iter().min_by_key(|result| result.rank).unwrap();
    assert_eq!(last.path, hidden, "what is hidden comes last");

    let stopped = search_folder(&folder.0, &words, &|| true, &mut |_| panic!("no results after a stop"));
    assert_eq!(stopped, Ok(None));
    let missing = search_folder(&folder.0.join("nothing"), &words, &|| false, &mut |_| {});
    assert_eq!(missing, Err(ListError::Missing));
}
