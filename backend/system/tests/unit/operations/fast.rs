use std::{
    collections::BTreeMap,
    fs::{self, File},
    os::windows::fs::{FileExt, MetadataExt, OpenOptionsExt},
    process::Command,
    time::SystemTime,
};

use super::super::{
    Outcome, Work,
    fast_file::LARGE,
    run_with,
    tests::{Temp, copy_by_windows, done, reasons, to},
};
use super::*;
use crate::folders::long_path;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_ARCHIVE, FILE_FLAG_BACKUP_SEMANTICS};

fn by_windows(from: &Path, target: &Path) -> Vec<Outcome> {
    copy_by_windows(&[to(from, target, false)], &|| false)
}

/// Everything a copy should keep, by the path inside.
fn looks(root: &Path) -> BTreeMap<String, String> {
    let mut all = BTreeMap::new();
    let mut left = vec![root.to_path_buf()];
    while let Some(path) = left.pop() {
        let data = fs::symlink_metadata(&path).unwrap();
        let rights = Command::new("icacls").arg(&path).output().unwrap().stdout;
        let rights = String::from_utf8_lossy(&rights).replace(path.to_str().unwrap(), "");
        let rights: Vec<_> = rights.split_whitespace().collect();
        // For folders Windows' engine keeps neither.
        let modified = (!data.is_dir()).then(|| data.modified().unwrap());
        let stream = fs::read_to_string(format!("{}:mark", path.display())).ok().filter(|_| !data.is_dir());
        let content = if data.is_dir() { Vec::new() } else { fs::read(&path).unwrap() };
        let look = format!(
            "{:x} {modified:?} {stream:?} {} {}",
            // Windows marks every folder it makes as "to be backed up".
            data.file_attributes() | if data.is_dir() { FILE_ATTRIBUTE_ARCHIVE.0 } else { 0 },
            content.len(),
            rights.join(" ")
        );
        all.insert(path.strip_prefix(root).unwrap().to_str().unwrap().to_owned(), look);
        if data.is_dir() {
            left.extend(fs::read_dir(&path).unwrap().map(|entry| entry.unwrap().path()));
        }
    }
    all
}

/// A folder with one of everything.
fn odd_tree(temp: &Temp) -> PathBuf {
    let tree = temp.path("tree");
    temp.file("tree/deep/er/a.txt", "a");
    temp.file("tree/empty.txt", "");
    fs::create_dir(tree.join("nothing inside")).unwrap();
    let marked = temp.file("tree/marked.txt", "marked");
    fs::write(format!("{}:mark", marked.display()), "from the internet").unwrap();
    fs::write(format!("{}:mark", tree.join("deep").display()), "on a folder").unwrap();
    let hidden = temp.file("tree/hidden.txt", "hidden");
    assert!(Command::new("attrib").args(["+h", "+s"]).arg(&hidden).status().unwrap().success());
    let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    for path in [&marked, &tree.join("deep/er"), &tree.join("deep"), &tree] {
        let mut open = File::options();
        open.write(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0).open(path).unwrap().set_modified(old).unwrap();
    }
    tree
}

fn copy(list: &[Transfer], signals: Signals<'_>, report: &mut dyn FnMut(Progress)) -> Result<Copied, OperationError> {
    super::copy(list, Care::default(), false, signals, report)
}

#[test]
fn the_result_is_the_same_as_from_windows() {
    let temp = Temp::new();
    let tree = odd_tree(&temp);
    let (ours, theirs) = (temp.path("ours"), temp.path("theirs"));
    let copied = copy(&[to(&tree, &ours, false)], Signals::NONE, &mut |_| {}).unwrap();
    assert_eq!((copied.outcomes, copied.inside), (vec![done(&ours)], vec![]));
    assert_eq!(by_windows(&tree, &theirs), [done(&theirs)]);
    let (ours, theirs) = (looks(&ours), looks(&theirs));
    assert!(ours.keys().eq(theirs.keys()));
    for (name, look) in &ours {
        assert_eq!(Some(look), theirs.get(name), "{name}");
    }
}

#[test]
fn a_large_file_keeps_its_date_attributes_and_streams_too() {
    let temp = Temp::new();
    let big = large_file(&temp, "big.bin", LARGE + 12_345);
    fs::write(format!("{}:mark", big.display()), "from the internet".repeat(9_000)).unwrap();
    fs::write(format!("{}:other", big.display()), "").unwrap();
    let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    File::options().write(true).open(&big).unwrap().set_modified(old).unwrap();
    let (ours, theirs) = (temp.path("ours.bin"), temp.path("theirs.bin"));
    let mut last = Progress::default();
    let copied = copy(&[to(&big, &ours, false)], Signals::NONE, &mut |now| last = now).unwrap();
    assert_eq!(copied.outcomes, [done(&ours)]);
    assert_eq!((last.items_done, last.bytes_done), (1, LARGE + 12_345));
    by_windows(&big, &theirs);
    assert_eq!(looks(&ours), looks(&theirs));
    assert!(fs::read(&ours).unwrap() == fs::read(&big).unwrap());
}

/// Numbers that differ everywhere, so that a wrong place is noticed.
fn large_file(temp: &Temp, name: &str, size: u64) -> PathBuf {
    let numbers: Vec<u8> = (0..size / 8 + 1).flat_map(|number| number.to_le_bytes()).collect();
    let path = temp.path(name);
    fs::write(&path, &numbers[..size as usize]).unwrap();
    path
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> =
        fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

#[test]
fn a_file_that_does_not_work_is_named_and_the_rest_carries_on() {
    let temp = Temp::new();
    for number in 0..40 {
        temp.file(&format!("tree/{}/{number}.txt", number % 4), "x");
    }
    let busy = temp.path("tree").join("2").join("6.txt");
    let _lock = File::options().read(true).share_mode(0).open(&busy).unwrap();
    let copied = copy(&[to(&temp.path("tree"), &temp.path("copy"), false)], Signals::NONE, &mut |_| {}).unwrap();
    let failed = Some(OperationError::InUse);
    assert_eq!(copied.outcomes, [Outcome { now_at: Some(temp.path("copy")), failed }]);
    let place = temp.path("copy").join("2").join("6.txt");
    assert_eq!(copied.inside, [Inside { index: 0, from: busy, to: place, reason: OperationError::InUse }]);
    let there: usize = (0..4).map(|folder| names(&temp.path(&format!("copy/{folder}"))).len()).sum();
    assert_eq!(there, 39);
}

#[test]
fn links_go_to_windows_and_their_failures_are_named_too() {
    let temp = Temp::new();
    temp.file("tree/a.txt", "a");
    let target = temp.file("other/b.txt", "b");
    let link = temp.path("tree").join("junction");
    let made = Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(target.parent().unwrap()).output();
    assert!(made.unwrap().status.success());
    let (ours, theirs) = (temp.path("ours"), temp.path("theirs"));
    let copied = copy(&[to(&temp.path("tree"), &ours, false)], Signals::NONE, &mut |_| {}).unwrap();
    let expected = by_windows(&temp.path("tree"), &theirs);
    assert_eq!(copied.outcomes[0].failed, expected[0].failed);
    assert_eq!(names(&ours), names(&theirs));
}

/// Stops the copy of `big` after some bytes, the way a removed drive does: the part stays.
fn cut_off(big: &Path, target: &Path, bytes: usize) -> PathBuf {
    let part = super::super::partial::partial_path(big, Look::of(&fs::metadata(big).unwrap()), target);
    fs::write(&part, &fs::read(big).unwrap()[..bytes]).unwrap();
    part
}

#[test]
fn a_cut_off_file_goes_on_from_where_it_stopped() {
    let temp = Temp::new();
    let big = large_file(&temp, "big.bin", LARGE + (8 << 20));
    let target = temp.path("to.bin");
    let long = |path: &Path| long_path(path).unwrap();
    let part = cut_off(&long(&big), &long(&target), 50 << 20);
    // A power cut can leave the end of the part empty.
    File::options().write(true).open(&part).unwrap().seek_write(&[0; 4096], (50 << 20) - 4096).unwrap();
    let mut first = None;
    let copied = copy(&[to(&big, &target, false)], Signals::NONE, &mut |now| {
        first = first.or((now.bytes_done > 0).then_some(now.bytes_done));
    });
    assert_eq!(copied.unwrap().outcomes, [done(&target)]);
    assert!(first.unwrap() >= 49 << 20, "it began again: {first:?}");
    assert!(fs::read(&target).unwrap() == fs::read(&big).unwrap());
    assert!(!part.exists());
}

#[test]
fn a_hidden_part_of_an_earlier_try_is_no_problem() {
    let temp = Temp::new();
    let (small, target) = (temp.file("a.txt", "a"), temp.path("to.txt"));
    let part = cut_off(&long_path(&small).unwrap(), &long_path(&target).unwrap(), 1);
    let hidden = Command::new("attrib").args(["+h", "+r"]).arg(temp.0.join(part.file_name().unwrap())).status();
    assert!(hidden.unwrap().success());
    assert_eq!(copy(&[to(&small, &target, false)], Signals::NONE, &mut |_| {}).unwrap().outcomes, [done(&target)]);
    assert_eq!(names(&temp.0), ["a.txt", "to.txt"]);
}

#[test]
fn a_part_of_another_content_is_never_used() {
    let temp = Temp::new();
    let big = large_file(&temp, "big.bin", LARGE);
    let target = temp.path("to.bin");
    let part = cut_off(&long_path(&big).unwrap(), &long_path(&target).unwrap(), 50 << 20);
    let mut changed = fs::read(&big).unwrap();
    changed[7] = 200;
    fs::write(&big, &changed).unwrap();
    assert_eq!(copy(&[to(&big, &target, false)], Signals::NONE, &mut |_| {}).unwrap().outcomes, [done(&target)]);
    assert!(fs::read(&target).unwrap() == changed);
    // It is of no use to anyone now.
    super::super::remove_partials(&target);
    assert!(!part.exists());
}

#[test]
fn a_file_that_changes_while_the_copy_stands_still_starts_again() {
    let temp = Temp::new();
    let big = large_file(&temp, "big.bin", LARGE * 4);
    let target = temp.path("to.bin");
    let (paused, rested) = (std::cell::Cell::new(false), std::cell::Cell::new(false));
    // Only called when every thread stands still, and the copy stays paused until then.
    let rest = || {
        if paused.get() {
            rested.set(true);
            File::options().write(true).open(&big).unwrap().seek_write(b"changed", 0).unwrap();
            std::thread::sleep(Duration::from_millis(300));
            paused.set(false);
        }
    };
    let signals = Signals { paused: &|| paused.get(), rest: &rest, ..Signals::NONE };
    let copied = copy(&[to(&big, &target, false)], signals, &mut |now| {
        if now.bytes_done > 0 && now.items_done == 0 && !rested.get() {
            paused.set(true);
        }
    });
    assert_eq!(copied.unwrap().outcomes, [done(&target)]);
    assert!(fs::read(&target).unwrap() == fs::read(&big).unwrap());
    assert_eq!(names(&temp.0), ["big.bin", "to.bin"]);
}

#[test]
fn a_stop_leaves_no_part_behind() {
    let temp = Temp::new();
    for number in 0..6 {
        large_file(&temp, &format!("{number}.bin"), LARGE);
    }
    let folder = temp.path("to");
    fs::create_dir(&folder).unwrap();
    let list: Vec<_> = (0..6)
        .map(|number| to(&temp.path(&format!("{number}.bin")), &folder.join(format!("{number}")), false))
        .collect();
    let far = std::cell::Cell::new(false);
    let signals = Signals { stopped: &|| far.get(), ..Signals::NONE };
    let copied =
        run_with(Work::Copy(&list), Care::default(), signals, &mut |now| far.set(now.bytes_done > 1 << 20)).unwrap();
    let complete = copied.outcomes.iter().filter(|outcome| outcome.failed.is_none()).count();
    assert_eq!(names(&folder).len(), complete);
    assert!(copied.outcomes.iter().all(|outcome| outcome.failed.is_some() != outcome.now_at.is_some()));
}

#[test]
fn a_folder_that_was_stopped_is_never_called_done() {
    let temp = Temp::new();
    for number in 0..2_000 {
        temp.file(&format!("tree/{}/{number}.txt", number % 9), "x");
    }
    let far = std::cell::Cell::new(false);
    let signals = Signals { stopped: &|| far.get(), ..Signals::NONE };
    let target = temp.path("copy");
    let copied =
        run_with(Work::Copy(&[to(&temp.path("tree"), &target, false)]), Care::default(), signals, &mut |now| {
            far.set(now.items_done > 20);
        });
    let there: usize = (0..9).map(|folder| names(&target.join(folder.to_string())).len()).sum();
    assert_eq!(copied.unwrap().outcomes[0].failed.is_none(), there == 2_000, "{there}");
}

#[test]
fn a_name_that_was_taken_at_the_last_moment_is_not_replaced() {
    let temp = Temp::new();
    let (one, two) = (temp.file("1/a.txt", "one"), temp.file("2/a.txt", "two"));
    let target = temp.path("a.txt");
    let copied = copy(&[to(&one, &target, false), to(&two, &target, false)], Signals::NONE, &mut |_| {}).unwrap();
    assert_eq!(reasons(&copied.outcomes), [None, None]);
    let mut texts: Vec<_> =
        copied.outcomes.iter().map(|outcome| fs::read_to_string(outcome.now_at.as_ref().unwrap()).unwrap()).collect();
    texts.sort();
    assert_eq!(texts, ["one", "two"]);
}

#[test]
fn deep_paths_and_an_empty_list_are_no_problem() {
    let temp = Temp::new();
    let mut deep = long_path(&temp.path("tree")).unwrap();
    for _ in 0..12 {
        deep.push("a name with thirty-two letters..");
        deep.set_file_name("a name with thirty-two letters x");
        deep.push("x");
    }
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join("a.txt"), "deep").unwrap();
    let target = temp.path("copy");
    let copied = copy(&[to(&temp.path("tree"), &target, false)], Signals::NONE, &mut |_| {}).unwrap();
    assert_eq!(copied.outcomes, [done(&target)]);
    let inside = deep.strip_prefix(long_path(&temp.path("tree")).unwrap()).unwrap().join("a.txt");
    assert_eq!(fs::read_to_string(long_path(&target).unwrap().join(inside)).unwrap(), "deep");
    assert!(copy(&[], Signals::NONE, &mut |_| {}).unwrap().outcomes.is_empty());
}

#[test]
fn files_side_by_side_are_in_different_folders() {
    let temp = Temp::new();
    for name in ["tree/a/1", "tree/a/2", "tree/a/3", "tree/b/1", "tree/b/2", "tree/c/1", "x", "y"] {
        temp.file(name, name);
    }
    let list = ["tree", "x", "y"].map(|name| to(&temp.path(name), &temp.path(&format!("new {name}")), false));
    let mut found = Found {
        list: &list,
        care: Care::default(),
        moving: false,
        paths: Vec::new(),
        folders: Vec::new(),
        files: Vec::new(),
        for_windows: Vec::new(),
        copied: Copied { outcomes: vec![Outcome { now_at: None, failed: None }; list.len()], inside: Vec::new() },
    };
    found.look(&Gate::default(), Signals::NONE, &mut Progress::default(), &mut |_| {});
    // Whatever the drive of the test is, `spread` may leave the order only to one thread.
    let is_spread = found.threads() > 1;
    found.spread();
    let order: Vec<_> = found.files.iter().map(|file| (file.index, file.inside.to_str().unwrap())).collect();
    if is_spread {
        let first = [(1, ""), (0, r"a\1"), (0, r"b\1"), (0, r"c\1")];
        assert_eq!(order, [&first[..], &[(2, ""), (0, r"a\2"), (0, r"b\2"), (0, r"a\3")]].concat());
    }
    assert_eq!(order.len(), 8, "none is lost");
}

/// How `tools/bench/README.md` measures the copy of many small files.
#[test]
#[ignore = "takes minutes, and only a release build on a quiet PC says something"]
fn many_small_files_against_windows() {
    let count = std::env::var("FILES").ok().and_then(|count| count.parse().ok()).unwrap_or(20_000);
    let temp = Temp::new();
    for number in 0..count {
        temp.file(&format!("tree/{}/{number}.txt", number / 100), &"0123456789".repeat(number % 1_000));
    }
    for round in 0..3 {
        let (ours, theirs) = (temp.path("ours"), temp.path("theirs"));
        let started = Instant::now();
        assert_eq!(by_windows(&temp.path("tree"), &theirs), [done(&theirs)]);
        let windows = started.elapsed();
        let started = Instant::now();
        copy(&[to(&temp.path("tree"), &ours, false)], Signals::NONE, &mut |_| {}).unwrap();
        let fast = started.elapsed();
        println!("round {round}: Windows {windows:?}, fast {fast:?}, {:.1} times", windows.div_duration_f64(fast));
        fs::remove_dir_all(ours).unwrap();
        fs::remove_dir_all(theirs).unwrap();
    }
}
