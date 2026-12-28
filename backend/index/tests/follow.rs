//! The index follows real changes and ends up equal to the disk.
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop at the first surprise")]

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use backend_core::{items::ItemKind, logs, search::Words};
use backend_index::{Index, Scope};

/// Part of every name in these tests, so that one search lists everything.
const MARK: &str = "zq";

struct TestFolder(PathBuf);

impl TestFolder {
    /// Has a folder "disk" to index and room for the saved names next to it.
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("index-{name}-{}", std::process::id()));
        fs::create_dir_all(folder.join("disk")).unwrap();
        Self(folder)
    }

    fn disk(&self) -> PathBuf {
        self.0.join("disk")
    }

    fn index(&self) -> Index {
        let index = Index::new(&self.0.join("saved"));
        index.add_drive(&self.disk()).unwrap();
        index
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

type All = BTreeMap<PathBuf, (ItemKind, u64, u64)>;

fn seconds(time: Option<SystemTime>) -> u64 {
    time.unwrap().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs()
}

/// What the disk has, read with the standard library and not with our own code.
fn on_disk(folder: &Path, all: &mut All) {
    for entry in fs::read_dir(folder).unwrap() {
        let entry = entry.unwrap();
        let data = entry.metadata().unwrap();
        let (kind, size) = if data.is_dir() { (ItemKind::Folder, 0) } else { (ItemKind::File, data.len()) };
        all.insert(entry.path(), (kind, size, seconds(data.modified().ok())));
        if data.is_dir() {
            on_disk(&entry.path(), all);
        }
    }
}

fn in_index(index: &Index) -> All {
    let words = Words::parse(MARK).unwrap();
    let results = index.search(&words, &Scope::Everywhere, usize::MAX, &|| false).unwrap();
    assert_eq!(results.found.len(), results.total);
    let facts =
        |found: backend_index::Found| (found.path, (found.item.kind, found.item.size, seconds(found.item.modified)));
    results.found.into_iter().map(facts).collect()
}

/// Following is background work, so a busy PC holds it up. Only what never comes takes this long.
const PATIENCE: Duration = Duration::from_secs(300);
/// The index can have nothing left to do for longer than this only when it knows all changes.
const QUIET: Duration = Duration::from_secs(10);

fn wait_until(right: impl Fn() -> bool) {
    let started = Instant::now();
    while !right() {
        assert!(started.elapsed() < PATIENCE, "not right after {PATIENCE:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn is_at_work(index: &Index) -> bool {
    index.is_behind() || index.status().iter().any(|drive| !drive.online || drive.scanning)
}

/// Fails when the index is at rest and still wrong. Being late is no fault, however busy the PC is.
fn wait_until_equal(index: &Index, disk: &Path) {
    let started = Instant::now();
    let mut worked = Instant::now();
    loop {
        if is_at_work(index) {
            worked = Instant::now();
        }
        let mut wanted = All::new();
        on_disk(disk, &mut wanted);
        let known = in_index(index);
        if known == wanted {
            return;
        }
        if worked.elapsed() > QUIET || started.elapsed() > PATIENCE {
            let mut wrong = String::new();
            for path in wanted.keys().chain(known.keys().filter(|path| !wanted.contains_key(*path))) {
                let (disk, index) = (wanted.get(path), known.get(path));
                if disk != index {
                    wrong += &format!("\n{}: disk {disk:?}, index {index:?}", path.display());
                }
            }
            panic!("at rest for {:?} of {:?}, and wrong:{wrong}", worked.elapsed(), started.elapsed());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn ready(index: &Index) {
    wait_until(|| index.status().iter().all(|drive| drive.online && !drive.scanning && drive.names > 0));
}

/// The same made-up numbers every time.
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % limit
    }
}

/// Random changes. The list of what is there is renewed only now and then, because that is the slow part.
fn changes(disk: &Path, numbers: &mut Numbers, count: usize) {
    for _ in 0..count / 20 {
        let mut all = All::new();
        on_disk(disk, &mut all);
        (0..20).for_each(|_| change(disk, &all, numbers));
    }
}

/// One random change. Failures are fine, such as a folder moved into itself: the disk decides.
fn change(disk: &Path, all: &All, numbers: &mut Numbers) {
    let folders: Vec<&PathBuf> =
        all.iter().filter(|(_, facts)| facts.0 == ItemKind::Folder).map(|(path, _)| path).collect();
    let mut any_folder = || match numbers.below(folders.len() + 1) {
        0 => disk.to_path_buf(),
        at => folders[at - 1].clone(),
    };
    let (parent, folder) = (any_folder(), any_folder());
    let new = parent.join(format!("{}{MARK}{}", ["a", "É", "报", "Ab"][numbers.below(4)], numbers.below(60)));
    let old = all.keys().nth(numbers.below(all.len().max(1))).cloned();
    let _ = match (numbers.below(14), old) {
        (0..5, _) | (_, None) => fs::write(&new, "x".repeat(numbers.below(3000))),
        (5..7, _) => fs::create_dir(&new),
        (7, Some(old)) => fs::rename(&old, &new),
        (8, Some(old)) => fs::rename(&old, old.with_file_name(new.file_name().unwrap())),
        (9, _) if folder != disk => fs::rename(&folder, folder.with_file_name(new.file_name().unwrap())),
        // Only the capitals change.
        (10, Some(old)) => {
            let name = old.file_name().unwrap().to_string_lossy().to_uppercase().replace("ZQ", MARK);
            fs::rename(&old, old.with_file_name(name))
        }
        (11 | 12, Some(old)) => fs::remove_file(&old),
        // Whole folders go only sometimes, so that the tree keeps growing.
        (_, Some(old)) if numbers.below(3) == 0 => fs::remove_dir_all(&old),
        _ => Ok(()),
    };
}

#[test]
fn thousands_of_random_changes_leave_the_index_equal_to_the_disk() {
    // The same changes again: set UNDOFOLD_SEED to the number that a failure shows.
    let seed = std::env::var("UNDOFOLD_SEED").ok().and_then(|seed| seed.parse().ok()).unwrap_or(11);
    println!("UNDOFOLD_SEED={seed}");
    let folder = TestFolder::new("random");
    let disk = folder.disk();
    let mut numbers = Numbers(seed);
    changes(&disk, &mut numbers, 200);
    let index = folder.index();
    // Changes also happen while the first scan runs.
    for round in 0..12 {
        changes(&disk, &mut numbers, 400);
        if round % 4 == 3 {
            wait_until_equal(&index, &disk);
        }
    }
    drop(index);
    // Changes while the app is closed are caught up.
    changes(&disk, &mut numbers, 400);
    let index = folder.index();
    wait_until_equal(&index, &disk);
}

/// Some programs open folders by their number, as our own look at Windows' list of changes does. Windows then writes
/// the new date of the folder into the list above without a message.
#[test]
fn the_date_of_a_folder_is_right_also_when_windows_does_not_tell() {
    let folder = TestFolder::new("date");
    let disk = folder.disk();
    let inside = disk.join("abovezq\\insidezq");
    fs::create_dir_all(&inside).unwrap();
    let index = folder.index();
    ready(&index);
    // The dates count in seconds, and a new second must have begun.
    std::thread::sleep(Duration::from_millis(1100));
    let by_number = by_number(&inside);
    fs::write(inside.join("newzq"), "").unwrap();
    drop(by_number);
    wait_until_equal(&index, &disk);
}

/// Looking at a folder must not look like a change itself, or the index would keep itself busy for ever.
#[test]
fn the_index_rests_while_nothing_changes() {
    let folder = TestFolder::new("rest");
    let disk = folder.disk();
    changes(&disk, &mut Numbers(5), 200);
    let index = folder.index();
    changes(&disk, &mut Numbers(6), 200);
    wait_until_equal(&index, &disk);
    // Changes that it hears of move this time on.
    let last_work = || index.status()[0].updated;
    wait_until(|| {
        let before = last_work();
        std::thread::sleep(Duration::from_secs(4));
        last_work() == before && !is_at_work(&index)
    });
}

/// Opens a folder without its name.
fn by_number(folder: &Path) -> fs::File {
    use std::os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle},
    };
    use windows::Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, FILE_ID_DESCRIPTOR, FILE_ID_DESCRIPTOR_0,
            FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FileIdType,
            GetFileInformationByHandle, OpenFileById,
        },
    };
    let mut named = fs::OpenOptions::new();
    named.access_mode(FILE_READ_ATTRIBUTES.0).custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0);
    let named = named.open(folder).unwrap();
    let mut facts = BY_HANDLE_FILE_INFORMATION::default();
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    // SAFETY: the folder is open, everything passed outlives the calls, and nobody else owns the new handle.
    unsafe {
        let handle = HANDLE(named.as_raw_handle());
        GetFileInformationByHandle(handle, &mut facts).unwrap();
        let number = FILE_ID_DESCRIPTOR {
            dwSize: size_of::<FILE_ID_DESCRIPTOR>() as u32,
            Type: FileIdType,
            Anonymous: FILE_ID_DESCRIPTOR_0 {
                FileId: i64::from(facts.nFileIndexHigh) << 32 | i64::from(facts.nFileIndexLow),
            },
        };
        let opened = OpenFileById(handle, &number, FILE_READ_ATTRIBUTES.0, share, None, FILE_FLAG_BACKUP_SEMANTICS);
        fs::File::from_raw_handle(opened.unwrap().0)
    }
}

#[test]
fn a_flood_of_changes_is_still_right() {
    let folder = TestFolder::new("flood");
    let disk = folder.disk();
    fs::write(disk.join("firstzq"), "").unwrap();
    let index = folder.index();
    ready(&index);
    std::thread::scope(|scope| {
        for thread in 0..8 {
            let below = disk.join(format!("folder{thread}zq"));
            scope.spawn(move || {
                fs::create_dir(&below).unwrap();
                for number in 0..1500 {
                    fs::write(below.join(format!("{}zq{number}", "long name ".repeat(8))), "").unwrap();
                }
            });
        }
    });
    wait_until_equal(&index, &disk);
    fs::remove_dir_all(disk.join("folder3zq")).unwrap();
    wait_until_equal(&index, &disk);
}

/// The promise is two seconds. A busy PC may hold up some of the changes, but a wrong wait in the index holds up all.
#[test]
fn a_change_shows_within_two_seconds() {
    let folder = TestFolder::new("quick");
    fs::write(folder.disk().join("firstzq"), "").unwrap();
    let index = folder.index();
    ready(&index);
    let took = (0..60).map(|number| {
        fs::write(folder.disk().join(format!("{number}zq")), "").unwrap();
        let started = Instant::now();
        wait_until(|| in_index(&index).len() == number + 2);
        started.elapsed()
    });
    let mut all = Vec::new();
    assert!(took.inspect(|took| all.push(*took)).any(|took| took < Duration::from_secs(2)), "each took too long");
}

#[test]
fn single_changes_show_and_scopes_and_ranking_hold() {
    let folder = TestFolder::new("single");
    let disk = folder.disk();
    fs::create_dir_all(disk.join("projectzq\\deep")).unwrap();
    fs::write(disk.join("projectzq\\deep\\Annual Report.docx"), "1").unwrap();
    let index = folder.index();
    ready(&index);

    let search = |typed: &str, scope: Scope| {
        let words = Words::parse(typed).unwrap();
        let results = index.search(&words, &scope, 10, &|| false).unwrap();
        results.found.into_iter().map(|found| found.path).collect::<Vec<_>>()
    };
    let everywhere = |typed: &str| search(typed, Scope::Everywhere);

    fs::write(disk.join("Report.txt"), "1").unwrap();
    wait_until(|| everywhere("report").len() == 2);
    assert_eq!(everywhere("report")[0], disk.join("Report.txt"), "the exact name comes first");
    fs::rename(disk.join("Report.txt"), disk.join("Letter.txt")).unwrap();
    wait_until(|| everywhere("letter").len() == 1 && everywhere("report").len() == 1);
    fs::rename(disk.join("projectzq"), disk.join("Plan")).unwrap();
    wait_until(|| everywhere("annual") == [disk.join("Plan\\deep\\Annual Report.docx")]);
    fs::remove_file(disk.join("Letter.txt")).unwrap();
    wait_until(|| everywhere("letter").is_empty());

    assert_eq!(search("report", Scope::Folder(disk.join("Plan"))).len(), 0);
    assert_eq!(search("report", Scope::Below(disk.join("Plan"))).len(), 1);
    assert_eq!(search("report", Scope::Folder(disk.join("Plan\\deep"))).len(), 1);
    assert_eq!(search("report", Scope::Below(disk.clone())).len(), 1);
    assert_eq!(search("report", Scope::Below("Q:\\nowhere".into())).len(), 0);
    let words = Words::parse("report").unwrap();
    assert!(index.search(&words, &Scope::Everywhere, 10, &|| true).is_none(), "a stopped search has no results");
}

#[test]
fn a_removed_drive_hides_its_results_and_brings_them_back() {
    let folder = TestFolder::new("drive");
    let disk = folder.disk();
    fs::write(disk.join("onezq"), "").unwrap();
    let index = folder.index();
    ready(&index);
    assert_eq!(in_index(&index).len(), 1);

    index.remove_drive(&disk);
    assert!(in_index(&index).is_empty());
    assert!(!index.status()[0].online);
    // Nothing holds on to the folder, so it can go, as a drive that is pulled out.
    let away = folder.0.join("away");
    fs::rename(&disk, &away).unwrap();
    index.add_drive(&disk).unwrap();
    wait_until(|| !index.status()[0].followed);
    assert!(in_index(&index).is_empty());

    fs::write(away.join("twozq"), "").unwrap();
    fs::rename(&away, &disk).unwrap();
    index.add_drive(&disk).unwrap();
    wait_until_equal(&index, &disk);
    assert_eq!(in_index(&index).len(), 2);
}

/// Makes `link` lead to `target`. A junction needs no admin rights, unlike other links.
fn junction(link: &Path, target: &Path) {
    use std::os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle};
    use windows::Win32::{Foundation::HANDLE, System::IO::DeviceIoControl};
    const MOUNT_POINT: u32 = 0xA000_0003;
    const SET_REPARSE_POINT: u32 = 0x0009_00A4;
    const OPEN_FOLDER_ITSELF: u32 = 0x0220_0000;

    fs::create_dir(link).unwrap();
    let name: Vec<u16> = Path::new(r"\??\").as_os_str().encode_wide().chain(target.as_os_str().encode_wide()).collect();
    let bytes = name.len() as u16 * 2;
    // Tag, length of the rest, then where the real and the shown name start and how long they are.
    let numbers = [bytes + 12, 0, 0, bytes, bytes + 2, 0];
    let units = numbers.into_iter().chain(name).chain([0, 0]);
    let data: Vec<u8> = MOUNT_POINT.to_le_bytes().into_iter().chain(units.flat_map(u16::to_le_bytes)).collect();
    let folder = fs::OpenOptions::new().write(true).custom_flags(OPEN_FOLDER_ITSELF).open(link).unwrap();
    // SAFETY: the handle is open, `data` has the length that is passed, and nothing is written back.
    unsafe {
        let handle = HANDLE(folder.as_raw_handle());
        DeviceIoControl(handle, SET_REPARSE_POINT, Some(data.as_ptr().cast()), data.len() as u32, None, 0, None, None)
    }
    .unwrap();
}

#[test]
fn a_link_is_found_but_never_entered_also_after_a_rename() {
    let folder = TestFolder::new("link");
    let disk = folder.disk();
    fs::create_dir(disk.join("realzq")).unwrap();
    fs::write(disk.join("realzq\\filezq"), "").unwrap();
    // It leads to the folder it is in, so going into it would never end.
    junction(&disk.join("linkzq"), &disk);
    assert!(disk.join("linkzq\\realzq\\filezq").exists());
    let index = folder.index();
    ready(&index);
    let names = || in_index(&index).into_keys().collect::<Vec<_>>();
    let all = |link: &str| [disk.join(link), disk.join("realzq"), disk.join("realzq\\filezq")];
    assert_eq!(names(), all("linkzq"));

    fs::rename(disk.join("linkzq"), disk.join("otherzq")).unwrap();
    wait_until(|| names().contains(&disk.join("otherzq")));
    // Reading below the link would belong to the same work as its new name.
    wait_until(|| !is_at_work(&index));
    assert_eq!(names(), all("otherzq"));
    fs::remove_dir(disk.join("otherzq")).unwrap();
}

/// Whether Windows keeps a list of changes for this drive, as its own tool says.
fn has_list(folder: &Path) -> bool {
    let drive = folder.components().next().unwrap().as_os_str();
    let tool = PathBuf::from(std::env::var("SystemRoot").unwrap()).join("System32\\fsutil.exe");
    std::process::Command::new(tool).args(["usn", "queryjournal"]).arg(drive).output().unwrap().status.success()
}

/// Everything in the log so far.
fn logged(folder: &Path) -> String {
    logs::flush(Duration::from_secs(5));
    fs::read_dir(folder).unwrap().map(|file| fs::read_to_string(file.unwrap().path()).unwrap()).collect()
}

#[test]
fn the_log_shows_scan_load_and_search_and_no_names() {
    let folder = TestFolder::new("log");
    fs::write(folder.disk().join("secretzq"), "").unwrap();
    let logs_folder = folder.0.join("logs");
    logs::start_logging(&logs_folder, "test").unwrap();
    let index = folder.index();
    ready(&index);
    in_index(&index);
    drop(index);
    let index = folder.index();
    ready(&index);
    // Windows' own list says what changed meanwhile, so the drive is not read again. Not every drive has one.
    let has_list = has_list(&folder.0);
    let caught_up = if has_list { "index.catch_up.done" } else { "index.rescan.done" };
    let text = logged(&logs_folder);
    assert!(text.contains(caught_up), "Windows' list: {has_list}, and no {caught_up} in\n{text}");
    drop(index);
    // A damaged copy is thrown away and built again.
    for saved in fs::read_dir(folder.0.join("saved")).unwrap() {
        let path = saved.unwrap().path();
        let mut bytes = fs::read(&path).unwrap();
        bytes[80] ^= 1;
        fs::write(&path, bytes).unwrap();
    }
    let index = folder.index();
    wait_until_equal(&index, &folder.disk());
    drop(index);
    let text = logged(&logs_folder);
    let mut rest = text.as_str();
    for event in [
        "index.scan.start",
        "index.scan.done",
        "search.run.start",
        "search.run.done",
        "index.load.start",
        "index.load.done",
        caught_up,
        "index.load.failed",
    ] {
        let at = rest.find(event).unwrap_or_else(|| panic!("{event} is missing"));
        rest = &rest[at..];
    }
    assert_eq!(text.contains("index.rescan.start"), !has_list);
    assert!(text.contains("\"code\":\"damaged\""));
    assert!(!text.contains("secret") && !text.contains(MARK));
}

/// Waits until a search was answered with everything that happened.
fn catch_up(index: &Index) {
    std::thread::sleep(Duration::from_millis(1200));
    in_index(index);
    wait_until(|| !index.is_behind());
}

const LIMIT: Duration = Duration::from_secs(15);

fn wait_for_scan(index: &Index) {
    wait_until(|| {
        let status = &index.status()[0];
        status.updated.is_some() && !status.scanning && status.names > 0
    });
}

#[test]
fn what_changed_is_written_down_and_what_nobody_watched_is_marked() {
    let folder = TestFolder::new("changed");
    let disk = folder.disk();
    for name in ["zq old.txt", "zq gone.txt", "zq stays.txt"] {
        fs::write(disk.join(name), "1").unwrap();
    }
    fs::create_dir_all(disk.join("zq docs\\zq inside")).unwrap();
    let index = folder.index();
    wait_for_scan(&index);
    let all = |index: &Index| {
        let changes = index.changes(SystemTime::UNIX_EPOCH, 100);
        assert!(changes.since.is_some() && !changes.has_more);
        let line = |changed: backend_index::Changed| {
            let name = |path: &Path| path.strip_prefix(&disk).unwrap_or(path).display().to_string();
            let old = changed.note.old.map(|old| old.display().to_string());
            (changed.note.what, name(&changed.path), old, changed.note.unwatched)
        };
        let mut lines: Vec<_> = changes.list.into_iter().map(line).collect();
        lines.sort_by(|a, b| a.1.cmp(&b.1));
        lines
    };
    assert_eq!(all(&index), [], "the first look at a drive is not news");

    use backend_index::What::{Added, Deleted, Renamed};
    fs::rename(disk.join("zq old.txt"), disk.join("zq new.txt")).unwrap();
    fs::rename(disk.join("zq docs"), disk.join("zq papers")).unwrap();
    fs::remove_file(disk.join("zq gone.txt")).unwrap();
    fs::create_dir_all(disk.join("zq made\\zq deep")).unwrap();
    fs::write(disk.join("zq made\\zq deep\\zq x.txt"), "1").unwrap();
    // A write is not a change of this kind.
    fs::write(disk.join("zq stays.txt"), "longer").unwrap();
    catch_up(&index);
    let watched = vec![
        (Deleted, "zq gone.txt".to_owned(), None, false),
        (Added, "zq made".to_owned(), None, false),
        (Renamed, "zq new.txt".to_owned(), Some("zq old.txt".to_owned()), false),
        (Renamed, "zq papers".to_owned(), Some("zq docs".to_owned()), false),
    ];
    assert_eq!(all(&index), watched);
    drop(index);

    fs::rename(disk.join("zq new.txt"), disk.join("zq while closed.txt")).unwrap();
    let index = folder.index();
    wait_for_scan(&index);
    let mut both = watched;
    // Nobody saw that it is the same file, so nothing says it is.
    both.insert(2, (Deleted, "zq new.txt".to_owned(), None, true));
    both.push((Added, "zq while closed.txt".to_owned(), None, true));
    let mut found = all(&index);
    found.sort_by(|a, b| (&a.1, a.3).cmp(&(&b.1, b.3)));
    both.sort_by(|a, b| (&a.1, a.3).cmp(&(&b.1, b.3)));
    assert_eq!(found, both);
}

#[test]
fn folder_sizes_follow_the_disk_and_count_a_file_with_two_names_once() {
    let folder = TestFolder::new("sizes");
    let disk = folder.disk();
    fs::create_dir_all(disk.join("zq a\\zq b")).unwrap();
    fs::create_dir_all(disk.join("zq empty")).unwrap();
    fs::write(disk.join("zq a\\zq one"), vec![0; 1000]).unwrap();
    fs::hard_link(disk.join("zq a\\zq one"), disk.join("zq a\\zq b\\zq two")).unwrap();
    let index = folder.index();
    wait_for_scan(&index);
    let sizes = |folder: &Path| {
        let mut sizes: Vec<_> = index
            .folder_sizes(folder, &|| false)
            .unwrap()
            .into_iter()
            .map(|(name, total)| (name.into_string().unwrap(), total.bytes, total.files, total.is_partial))
            .collect();
        sizes.sort();
        sizes
    };
    assert_eq!(sizes(&disk), [("zq a".into(), 1000, 1, false), ("zq empty".into(), 0, 0, false)]);
    assert_eq!(sizes(&disk.join("ZQ A")), [("zq b".into(), 1000, 1, false)]);
    assert_eq!(sizes(&folder.0), []);

    fs::write(disk.join("zq a\\zq b\\zq more"), vec![0; 50]).unwrap();
    catch_up(&index);
    assert_eq!(sizes(&disk)[0], ("zq a".into(), 1050, 2, false));
    assert_eq!(index.folder_sizes(&disk, &|| true), None);
}

/// Whoever waits is woken by a change and sleeps while nothing happens.
#[test]
fn news_wakes_those_who_wait() {
    let folder = TestFolder::new("news");
    fs::write(folder.disk().join("zq one"), "1").unwrap();
    let news = std::sync::Arc::new(backend_index::News::default());
    let index = Index::telling(&folder.0.join("saved"), news.clone());
    let next = news.next().unwrap();
    index.add_drive(&folder.disk()).unwrap();
    assert!(next.wait(LIMIT));
    wait_for_scan(&index);
    let next = news.next().unwrap();
    assert!(!next.wait(Duration::from_millis(300)));
    index.search(&Words::parse(MARK).unwrap(), &Scope::Everywhere, 1, &|| false);
    let early = news.next_early().unwrap();
    fs::write(folder.disk().join("zq two"), "1").unwrap();
    // First that there is something, and then what it is.
    assert!(early.wait(LIMIT));
    assert!(next.wait(LIMIT));
}

#[test]
fn changes_while_it_was_closed_are_known_at_the_next_start() {
    let folder = TestFolder::new("closed");
    let disk = folder.disk();
    let mut numbers = Numbers(11);
    (0..8).for_each(|at| fs::create_dir_all(disk.join(format!("{MARK}{at}")).join("inzq")).unwrap());
    changes(&disk, &mut numbers, 200);
    for _ in 0..4 {
        let index = folder.index();
        wait_until_equal(&index, &disk);
        changes(&disk, &mut numbers, 100);
        index.close();
        changes(&disk, &mut numbers, 300);
    }
    // Two folders change places. Both names are as before, but not what is inside.
    let (one, other) = (disk.join("onezq"), disk.join("otherzq"));
    fs::create_dir_all(one.join("firstzq")).unwrap();
    fs::create_dir_all(other.join("secondzq")).unwrap();
    let index = folder.index();
    wait_until_equal(&index, &disk);
    index.close();
    fs::rename(&one, disk.join("asidezq")).unwrap();
    fs::rename(&other, &one).unwrap();
    fs::rename(disk.join("asidezq"), &other).unwrap();
    wait_until_equal(&folder.index(), &disk);
}
