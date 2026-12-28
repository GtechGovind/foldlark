//! Checks of story M1-05 that need real folders.

use super::*;
use crate::folders::test_folder::TestFolder;
use std::{
    cell::Cell,
    collections::HashSet,
    fs,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::PathBuf,
    time::Instant,
};
use windows::Win32::{Foundation::HANDLE, System::IO::DeviceIoControl};

fn list(folder: &Path) -> Result<Vec<Item>, FolderError> {
    let mut all = Vec::new();
    let count = list_folder(folder, &|| false, &mut |batch| all.extend(batch))?;
    assert_eq!(count, Some(all.len() as u64));
    all.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(all)
}

fn names(folder: &Path) -> Vec<String> {
    list(folder).unwrap().into_iter().map(|item| item.name).collect()
}

#[test]
fn items_match_what_is_on_disk() {
    let test = TestFolder::new();
    let file = test.file("a.txt");
    fs::create_dir(test.0.join("b")).unwrap();
    let hidden = FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM;
    fs::OpenOptions::new().write(true).create_new(true).attributes(hidden.0).open(test.0.join("c")).unwrap();

    let items = list(&test.0).unwrap();
    assert_eq!(items.len(), 3);
    assert_eq!((items[0].name.as_str(), items[0].kind, items[0].size), ("a.txt", ItemKind::File, 4));
    assert_eq!(items[0].modified, Some(fs::metadata(&file).unwrap().modified().unwrap()));
    assert!(!items[0].hidden && !items[0].system && !items[0].cloud_only);
    assert_eq!((items[1].kind, items[1].size), (ItemKind::Folder, 0));
    assert!(items[2].hidden && items[2].system);
    assert_eq!(read_item(&file).as_ref(), Ok(&items[0]), "one item reads the same as the list");
}

#[test]
fn an_empty_folder_sends_no_batch() {
    let test = TestFolder::new();
    let ended = list_folder(&test.0, &|| false, &mut |_| panic!("nothing to send"));
    assert_eq!(ended, Ok(Some(0)));
}

#[test]
fn long_odd_and_foreign_names_open_and_show() {
    let test = TestFolder::new();
    let odd = ["CON", "NUL.txt", "dots...", "space ", "日本語", "العربية", "हिन्दी", "🙂", "e\u{301}"];
    let mut deep = test.0.clone();
    for name in odd {
        fs::create_dir(test.0.join(name)).unwrap();
        fs::write(test.0.join(name).join("inside."), "").unwrap();
        // The caller passes the path as the user sees it, without the long form.
        let shown = PathBuf::from(test.0.to_str().unwrap().trim_start_matches(r"\\?\")).join(name);
        assert_eq!(names(&shown), ["inside."], "{name}");
    }
    let mut expected = odd.map(str::to_owned);
    expected.sort();
    assert_eq!(names(&test.0), expected);

    for _ in 0..4 {
        deep.push("d".repeat(200));
        fs::create_dir(&deep).unwrap();
    }
    fs::write(deep.join("end"), "").unwrap();
    assert!(deep.as_os_str().len() > 800);
    assert_eq!(names(&deep), ["end"]);
}

#[test]
fn every_item_arrives_once_and_the_first_batch_is_small() {
    let test = TestFolder::new();
    for number in 0..3000 {
        test.file(&format!("file {number}"));
    }
    let mut sizes = Vec::new();
    let mut seen = HashSet::new();
    let count = list_folder(&test.0, &|| false, &mut |batch| {
        // Other files come and go while the folder is being listed.
        fs::write(test.0.join(format!("extra {}", sizes.len())), "").unwrap();
        let _ = fs::remove_file(test.0.join(format!("extra {}", sizes.len().wrapping_sub(1))));
        sizes.push(batch.len());
        for item in batch {
            assert!(seen.insert(item.name.clone()), "twice: {}", item.name);
        }
    });
    assert_eq!(count, Ok(Some(seen.len() as u64)));
    assert!((0..3000).all(|number| seen.contains(&format!("file {number}"))));
    assert!(sizes[0] < 500 && sizes[1] >= BATCH, "{sizes:?}");
}

#[test]
fn stopping_ends_before_the_next_batch() {
    let test = TestFolder::new();
    for number in 0..1000 {
        test.file(&number.to_string());
    }
    let batches = Cell::new(0);
    let ended = list_folder(&test.0, &|| batches.get() == 1, &mut |_| batches.set(batches.get() + 1));
    assert_eq!((ended, batches.get()), (Ok(None), 1));
}

#[test]
fn each_problem_has_its_own_reason() {
    let test = TestFolder::new();
    assert_eq!(list(&test.0.join("missing")), Err(FolderError::NotFound));
    assert_eq!(list(&test.0.join("missing").join("deeper")), Err(FolderError::NotFound));
    assert_eq!(list(&test.file("file")), Err(FolderError::NotAFolder));
    assert_eq!(list(Path::new("relative")), Err(FolderError::BadPath));
    assert_eq!(list(Path::new(r"\\localhost\no-such-share-here")), Err(FolderError::Network));
    // Windows keeps this folder from everyone, so opening it is refused and nothing is read.
    let guarded = PathBuf::from(std::env::var("SystemDrive").unwrap() + r"\System Volume Information");
    assert_eq!(list(&guarded), Err(FolderError::AccessDenied));
    if let Some(letter) = (b'A'..=b'Z').rev().find(|letter| !crate::drives::has_letter(*letter)) {
        let gone = PathBuf::from(format!(r"{}:\folder", char::from(letter)));
        assert_eq!(list(&gone), Err(FolderError::DriveGone));
    }
}

#[test]
fn a_link_to_its_own_parent_is_one_row() {
    let test = TestFolder::new();
    let link = test.0.join("loop");
    fs::create_dir(&link).unwrap();
    make_junction(&link, &test.0);
    assert_eq!(names(&test.0), ["loop"]);
    assert_eq!(names(&link), ["loop"], "opening the link itself shows its target");
    assert_eq!(list(&test.0).unwrap()[0].kind, ItemKind::Folder);
}

/// Turns an empty folder into a junction, which needs no special rights.
fn make_junction(link: &Path, target: &Path) {
    const SET_REPARSE_POINT: u32 = 0x0009_00A4;
    const MOUNT_POINT: u32 = 0xA000_0003;
    let target: Vec<u16> = target.to_str().unwrap().replacen(r"\\?\", r"\??\", 1).encode_utf16().collect();
    let bytes = u16::try_from(target.len() * 2).unwrap();
    let mut data = MOUNT_POINT.to_le_bytes().to_vec();
    for number in [bytes + 12, 0, 0, bytes, bytes + 2, 0] {
        data.extend(number.to_le_bytes());
    }
    data.extend(target.iter().flat_map(|unit| unit.to_le_bytes()));
    data.extend([0; 4]);
    let folder = fs::OpenOptions::new()
        .write(true)
        .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
        .open(link)
        .unwrap();
    // SAFETY: the handle is open and the pointer and length describe `data`.
    unsafe {
        let handle = HANDLE(folder.as_raw_handle());
        let size = u32::try_from(data.len()).unwrap();
        DeviceIoControl(handle, SET_REPARSE_POINT, Some(data.as_ptr().cast()), size, None, 0, None, None).unwrap();
    }
}

#[test]
fn cloud_only_comes_from_the_attributes() {
    let cloud_only = |flags: FILE_FLAGS_AND_ATTRIBUTES| new_item("a".into(), flags.0, 1, 1).cloud_only;
    assert!(cloud_only(FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS));
    assert!(cloud_only(FILE_ATTRIBUTE_RECALL_ON_OPEN));
    assert!(cloud_only(FILE_ATTRIBUTE_OFFLINE));
    assert!(!cloud_only(FILE_ATTRIBUTE_ARCHIVE | FILE_ATTRIBUTE_PINNED));
}

#[test]
fn strange_times_do_not_crash() {
    assert_eq!(time_from_windows(0), None);
    assert_eq!(time_from_windows(116_444_736_000_000_000), Some(SystemTime::UNIX_EPOCH));
    assert!(time_from_windows(1).is_some());
    let _ = time_from_windows(u64::MAX);
}

/// Run with: cargo test -p backend-system --release -- --ignored --nocapture speed
#[test]
#[ignore = "speed test: makes 100,000 files"]
fn speed_of_a_folder_with_100_000_files() {
    let test = TestFolder::new();
    for number in 0..100_000 {
        fs::File::create(test.0.join(format!("a usual file name {number}.txt"))).unwrap();
    }
    for _ in 0..5 {
        let started = Instant::now();
        let mut first = None;
        let count = list_folder(&test.0, &|| false, &mut |_| _ = first.get_or_insert_with(|| started.elapsed()));
        println!("{} items, first rows {:?}, all {:?}", count.unwrap().unwrap(), first.unwrap(), started.elapsed());
    }
}

/// One test, because a program has one log. Other tests write to it too, so jobs are found by their count.
#[test]
fn the_log_proves_each_story() {
    use crate::{drives::list_drives, folders::FolderWatch, signal::Signal};
    use backend_core::logs::{flush, start_logging};

    let (logs, test) = (TestFolder::new(), TestFolder::new());
    start_logging(&logs.0, "test").unwrap();
    for number in 0..1234 {
        test.file(&number.to_string());
    }
    list(&test.0).unwrap();
    assert!(list(&test.0.join("missing")).is_err());
    let watch = FolderWatch::open(&test.0).unwrap();
    for number in 0..77 {
        test.file(&format!("private {number}"));
    }
    let changed = Signal::new().unwrap();
    watch.run(&changed, &|| Duration::ZERO, &mut |_| changed.set()).unwrap();
    list_drives(&|| false, &mut |_| {}).unwrap();
    flush(Duration::from_secs(5));
    let log = fs::read_to_string(logs.0.join("test.log")).unwrap();

    let job_of = |event: &str, count: &str| {
        let line = log.lines().find(|line| line.contains(event) && line.contains(count)).unwrap();
        line.split("\"job\":").nth(1).unwrap().split(',').next().unwrap().to_owned()
    };
    let events = |job: String| -> Vec<&str> {
        let lines = log.lines().filter(|line| line.contains(&format!("\"job\":{job}")));
        lines.map(|line| line.split("\"event\":\"").nth(1).unwrap().split('"').next().unwrap()).collect()
    };
    let opened = events(job_of("folder.open.done", "\"count\":1234"));
    assert_eq!(opened, ["folder.open.start", "folder.open.first_rows", "folder.open.done"]);
    let watched = events(job_of("folder.watch.changed", "\"count\":77"));
    assert_eq!(watched, ["folder.watch.start", "folder.watch.changed", "folder.watch.done"]);
    let drives = events(job_of("drives.list.done", "\"count\":"));
    assert_eq!(drives, ["drives.list.start", "drives.list.done"]);
    assert!(log.contains("folder.open.failed") && log.contains("\"code\":\"not_found\""));
    assert!(!log.contains("private") && !log.contains("missing"), "names must stay out of the log");
}

/// Says that the folder goes as soon as nobody has it open, the way older programs delete.
fn delete_later(folder: &Path) {
    let opened = fs::OpenOptions::new()
        .access_mode(DELETE.0)
        .share_mode(7)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
        .open(folder)
        .unwrap();
    let gone = FILE_DISPOSITION_INFO { DeleteFile: true };
    // SAFETY: the handle is open, and the pointer and size describe `gone`.
    unsafe {
        let size = size_of::<FILE_DISPOSITION_INFO>() as u32;
        SetFileInformationByHandle(HANDLE(opened.as_raw_handle()), FileDispositionInfo, (&raw const gone).cast(), size)
    }
    .unwrap();
}

#[test]
fn a_folder_that_is_being_deleted_is_gone_and_not_closed_to_us() {
    let test = TestFolder::new();
    let going = test.0.join("going");
    fs::create_dir(&going).unwrap();
    let still_open = open_folder(&going, FILE_FLAGS_AND_ATTRIBUTES(0)).unwrap();
    delete_later(&going);
    assert_eq!(list(&going), Err(FolderError::NotFound));
    drop(still_open);
    assert_eq!(list(&going), Err(FolderError::NotFound));
}
