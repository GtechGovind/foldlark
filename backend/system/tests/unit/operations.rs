//! Real operations on real files, only inside a fresh temporary folder.

use std::{
    fs::{self, File},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, SystemTime},
};

use super::*;

/// A folder of its own for one test. It is removed at the end, also when the test fails.
pub(super) struct Temp(pub PathBuf);

impl Temp {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("explorer-operations-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir(&folder).unwrap();
        // The temporary folder may be written in the short 8.3 form.
        let long = fs::canonicalize(&folder).unwrap();
        Self(PathBuf::from(long.to_str().unwrap().trim_start_matches(r"\\?\")))
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    pub fn file(&self, name: &str, text: &str) -> PathBuf {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(super) fn to(from: &Path, to: &Path, replace: bool) -> Transfer {
    Transfer { from: from.into(), to: to.into(), replace }
}

pub(super) fn run_all(work: Work<'_>) -> Vec<Outcome> {
    run(work, &|| false, &mut |_| {}).unwrap()
}

/// A copy by Windows' own engine, which takes over what ours does not know.
pub(super) fn copy_by_windows(list: &[Transfer], stopped: &dyn Fn() -> bool) -> Vec<Outcome> {
    super::run_all(list, Step::Copy, Care::default(), Signals { stopped, paused: &|| false }, &mut |_| {}).unwrap()
}

pub(super) fn done(path: &Path) -> Outcome {
    Outcome { now_at: Some(path.into()), failed: None }
}

pub(super) fn reasons(outcomes: &[Outcome]) -> Vec<Option<OperationError>> {
    outcomes.iter().map(|outcome| outcome.failed).collect()
}

#[test]
fn copy_keeps_dates_attributes_and_everything_inside() {
    let temp = Temp::new();
    let file = temp.file("from/one.txt", "one");
    temp.file("from/deep/two.txt", "two");
    let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    File::options().write(true).open(&file).unwrap().set_modified(old).unwrap();
    let mut rights = fs::metadata(&file).unwrap().permissions();
    rights.set_readonly(true);
    fs::set_permissions(&file, rights.clone()).unwrap();

    let copy = temp.path("copy");
    assert_eq!(run_all(Work::Copy(&[to(&temp.path("from"), &copy, false)])), [done(&copy)]);

    let copied = fs::metadata(copy.join("one.txt")).unwrap();
    assert_eq!(copied.modified().unwrap(), old);
    assert_eq!(copied.file_attributes(), fs::metadata(&file).unwrap().file_attributes());
    assert_eq!(fs::read_to_string(copy.join("deep/two.txt")).unwrap(), "two");
    assert_eq!(fs::read_to_string(&file).unwrap(), "one");

    // Read-only files would block the clean-up.
    #[allow(clippy::permissions_set_readonly_false)]
    rights.set_readonly(false);
    fs::set_permissions(&file, rights.clone()).unwrap();
    fs::set_permissions(copy.join("one.txt"), rights).unwrap();
}

#[test]
fn move_leaves_nothing_behind_and_can_give_a_new_name() {
    let temp = Temp::new();
    let file = temp.file("a.txt", "a");
    let folder = temp.file("tree/b.txt", "b").parent().unwrap().to_path_buf();
    fs::create_dir(temp.path("target")).unwrap();
    let (new_file, new_folder) = (temp.path("target/A new name.txt"), temp.path("target/tree"));

    let list = [to(&file, &new_file, false), to(&folder, &new_folder, false)];
    let mut last = Progress::default();
    let outcomes = run(Work::Move(&list), &|| false, &mut |progress| last = progress).unwrap();
    assert_eq!(outcomes, [done(&new_file), done(&new_folder)]);
    assert_eq!((last.items_done, last.items_total), (2, 2));
    assert!(!file.exists() && !folder.exists());
    assert_eq!(fs::read_to_string(new_folder.join("b.txt")).unwrap(), "b");
}

#[test]
fn a_taken_name_is_only_replaced_when_the_caller_says_so() {
    let temp = Temp::new();
    let (new, old, other) = (temp.file("new.txt", "new"), temp.file("x/old.txt", "old"), temp.file("x/b.txt", "b"));

    let list = [to(&new, &old, false), to(&new, &other, true), to(&new, &temp.path("x/c.txt"), false)];
    let outcomes = run_all(Work::Copy(&list));
    assert_eq!(reasons(&outcomes), [Some(OperationError::AlreadyExists), None, None]);
    assert_eq!(outcomes[1].now_at.as_deref(), Some(other.as_path()));
    assert_eq!(fs::read_to_string(&old).unwrap(), "old");
    assert_eq!(fs::read_to_string(&other).unwrap(), "new");
}

#[test]
fn a_folder_is_never_replaced_or_merged() {
    let temp = Temp::new();
    let new = temp.file("from/same.txt", "new");
    let old = temp.file("to/same.txt", "old");
    let (from, target) = (temp.path("from"), temp.path("to"));
    let list = [to(&from, &target, true), to(&new, &target, true), to(&from, &old, true)];
    for work in [Work::Copy(&list), Work::Move(&list)] {
        assert_eq!(reasons(&run_all(work)), [Some(OperationError::AlreadyExists); 3]);
    }
    assert_eq!(fs::read_to_string(old).unwrap(), "old");
}

#[test]
fn two_files_for_one_free_name_are_both_kept() {
    let temp = Temp::new();
    let (one, two) = (temp.file("1/a.txt", "one"), temp.file("2/a.txt", "two"));
    let target = temp.path("a.txt");
    let outcomes = run_all(Work::Move(&[to(&one, &target, true), to(&two, &target, true)]));
    assert_eq!(outcomes[0], done(&target));
    assert_eq!(fs::read_to_string(target).unwrap(), "one");
    assert_eq!(fs::read_to_string(outcomes[1].now_at.as_ref().unwrap()).unwrap(), "two");
}

#[test]
fn a_folder_never_goes_into_itself_and_a_file_never_replaces_itself() {
    let temp = Temp::new();
    let file = temp.file("folder/inside/a.txt", "a");
    let folder = temp.path("folder");
    let refused = [Some(OperationError::IntoItself)];

    let inside = [to(&folder, &temp.path("FOLDER/inside/folder"), false)];
    assert_eq!(reasons(&run_all(Work::Move(&inside))), refused);
    assert_eq!(reasons(&run_all(Work::Copy(&inside))), refused);
    let itself = [to(&file, &temp.path("folder/inside/A.TXT"), true)];
    assert_eq!(reasons(&run_all(Work::Move(&itself))), refused);
    assert_eq!(fs::read_to_string(&file).unwrap(), "a");
    assert_eq!(fs::read_dir(temp.path("folder/inside")).unwrap().count(), 1);
}

#[test]
fn a_file_in_use_is_listed_and_the_rest_continues() {
    let temp = Temp::new();
    let files = [temp.file("a.txt", "a"), temp.file("busy.txt", "busy"), temp.file("c.txt", "c")];
    let missing = temp.path("missing.txt");
    fs::create_dir(temp.path("to")).unwrap();
    let _lock = File::options().read(true).share_mode(0).open(&files[1]).unwrap();

    let list: Vec<_> =
        files.iter().chain([&missing]).map(|f| to(f, &temp.path("to").join(f.file_name().unwrap()), false)).collect();
    let mut failures = Vec::new();
    let outcomes = run(Work::Move(&list), &|| false, &mut |progress| failures.extend(progress.failures)).unwrap();
    let expected = [None, Some(OperationError::InUse), None, Some(OperationError::NotFound)];
    assert_eq!(reasons(&outcomes), expected);
    failures.sort_by_key(|(index, _)| *index);
    assert_eq!(failures, [(1, OperationError::InUse), (3, OperationError::NotFound)]);
    assert!(files[1].exists() && !temp.path("to/busy.txt").exists());
    assert!(temp.path("to/c.txt").exists());
}

#[test]
fn a_busy_file_deep_in_a_folder_is_reported_and_stays() {
    let temp = Temp::new();
    let busy = temp.file("tree/deep/busy.txt", "busy");
    temp.file("tree/z.txt", "z");
    let _lock = File::options().read(true).share_mode(0).open(&busy).unwrap();
    let outcomes = run_all(Work::Move(&[to(&temp.path("tree"), &temp.path("moved"), false)]));
    assert!(outcomes[0].failed.is_some());
    assert!(busy.exists());
}

#[test]
fn a_stopped_job_changes_nothing() {
    let temp = Temp::new();
    let file = temp.file("a.txt", "a");
    let outcomes = run(Work::Delete(std::slice::from_ref(&file)), &|| true, &mut |_| {}).unwrap();
    assert_eq!(reasons(&outcomes), [Some(OperationError::Cancelled)]);
    assert!(file.exists());
}

#[test]
fn rename_changes_capitals_but_never_replaces() {
    let temp = Temp::new();
    let file = temp.file("photo.txt", "photo");
    let taken = temp.file("taken.txt", "taken");

    let renamed = rename(&file, OsStr::new("PHOTO.txt")).unwrap();
    assert_eq!(renamed, temp.path("PHOTO.txt"));
    assert!(fs::read_dir(&temp.0).unwrap().any(|entry| entry.unwrap().file_name() == "PHOTO.txt"));

    assert_eq!(rename(&renamed, OsStr::new("Taken.txt")), Err(OperationError::AlreadyExists));
    assert_eq!(fs::read_to_string(&taken).unwrap(), "taken");
    for bad in [r"..\up.txt", "a/b", "", "..", "dot.", "stream.txt:x"] {
        assert_eq!(rename(&renamed, OsStr::new(bad)), Err(OperationError::BadName));
    }
    assert!(rename(&renamed, OsStr::new("what?.txt")).is_err());
    assert_eq!(rename(&renamed, OsStr::new("日本 é.txt")).unwrap(), temp.path("日本 é.txt"));
}

#[test]
fn a_folder_that_windows_marked_as_special_can_be_renamed_too() {
    let temp = Temp::new();
    let folder = temp.path("special");
    fs::create_dir(&folder).unwrap();
    let mut marked = fs::metadata(&folder).unwrap().permissions();
    marked.set_readonly(true);
    fs::set_permissions(&folder, marked).unwrap();
    let renamed = rename(&folder, OsStr::new("new")).unwrap();
    assert!(renamed.is_dir() && !folder.exists());
}

#[test]
fn new_items_are_empty_and_never_replace() {
    let temp = Temp::new();
    let (folder, file) = (temp.path("New folder"), temp.path("New file.txt"));
    assert_eq!(create(&folder, ItemKind::Folder).unwrap(), folder);
    assert_eq!(create(&file, ItemKind::File).unwrap(), file);
    assert!(folder.is_dir());
    assert_eq!(fs::metadata(&file).unwrap().len(), 0);
    assert_eq!(create(&file, ItemKind::File), Err(OperationError::AlreadyExists));
    assert_eq!(create(&temp.path("none/x"), ItemKind::File), Err(OperationError::NotFound));
    assert_eq!(create(&temp.path("stream.txt:x"), ItemKind::File), Err(OperationError::BadName));
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 2);
}

#[test]
fn delete_for_good_removes_folders_with_content() {
    let temp = Temp::new();
    let file = temp.file("tree/deep/a.txt", "a");
    let outcomes = run_all(Work::Delete(&[temp.path("tree")]));
    assert_eq!(outcomes, [Outcome { now_at: None, failed: None }]);
    assert!(!file.exists() && !temp.path("tree").exists());
}

#[test]
fn long_paths_work_and_a_too_long_new_folder_is_refused() {
    let temp = Temp::new();
    let file = temp.file("a.txt", "a");
    let deep = temp.path(&["a long folder name to get past the old limit of windows"; 5].join(r"\"));
    fs::create_dir_all(&deep).unwrap();
    let (copy, renamed) = (deep.join("b.txt"), deep.join("c.txt"));
    assert_eq!(run_all(Work::Copy(&[to(&file, &copy, false)])), [done(&copy)]);
    assert_eq!(rename(&copy, OsStr::new("c.txt")).unwrap(), renamed);
    let out = temp.path("out.txt");
    assert_eq!(run_all(Work::Move(&[to(&renamed, &out, false)])), [done(&out)]);
    assert_eq!(create(&deep.join("new"), ItemKind::Folder), Err(OperationError::PathTooLong));
}
