use super::{
    conflicts::{Answer, Conflict, Conflicts, Decision},
    danger::{Danger, DeleteRequest, ProtectedPlaces, check_delete},
    names::{
        check_name, clean_name, is_same_name, keep_both_name, rename_step, split_ending, version_name, without_number,
    },
    *,
};
use std::time::{Duration, UNIX_EPOCH};

fn paths(list: &[&str]) -> Vec<ItemPath> {
    list.iter().map(ItemPath::from).collect()
}

#[test]
fn bad_names_are_explained() {
    use OperationError::*;
    for (name, error) in [
        ("", EmptyName),
        ("a/b", ForbiddenCharacter('/')),
        (r"a\b", ForbiddenCharacter('\\')),
        ("what?", ForbiddenCharacter('?')),
        ("a:b", ForbiddenCharacter(':')),
        ("tab\t", ForbiddenCharacter('\t')),
        ("end.", EndsWithDotOrSpace),
        ("end ", EndsWithDotOrSpace),
        ("..", EndsWithDotOrSpace),
        ("CON", ReservedName),
        ("nul.txt", ReservedName),
        ("Aux .tar.gz", ReservedName),
        ("com1", ReservedName),
        ("LPT³.x", ReservedName),
        ("conin$", ReservedName),
    ] {
        assert_eq!(check_name(name), Err(error), "{name:?}");
    }
    assert_eq!(check_name(&"x".repeat(256)), Err(NameTooLong));
    // Each of these signs takes two of the 255 places.
    assert_eq!(check_name(&"😀".repeat(128)), Err(NameTooLong));
    for name in ["a", ".gitignore", " x", "console", "com", "com10", "COMx", "null", "a.con", "été 日本", "x..y"] {
        assert_eq!(check_name(name), Ok(()), "{name:?}");
    }
    assert_eq!(check_name(&"x".repeat(255)), Ok(()));
}

#[test]
fn the_ending_is_split_off_for_files_only() {
    assert_eq!(split_ending("photo.jpg", ItemKind::File), ("photo", ".jpg"));
    assert_eq!(split_ending("a.tar.gz", ItemKind::File), ("a.tar", ".gz"));
    assert_eq!(split_ending(".gitignore", ItemKind::File), (".gitignore", ""));
    assert_eq!(split_ending("v1.2", ItemKind::Folder), ("v1.2", ""));
}

#[test]
fn keep_both_finds_a_free_and_valid_name() {
    let free = |name: &str, kind, used: &[&str]| keep_both_name(name, kind, &|name| used.contains(&name));
    assert_eq!(free("photo.jpg", ItemKind::File, &[]), "photo (2).jpg");
    assert_eq!(free("photo.jpg", ItemKind::File, &["photo (2).jpg", "photo (3).jpg"]), "photo (4).jpg");
    assert_eq!(free("v1.2", ItemKind::Folder, &[]), "v1.2 (2)");
    let long = free(&format!("{}.jpg", "😀".repeat(125)), ItemKind::File, &[]);
    assert_eq!(check_name(&long), Ok(()));
    assert!(long.ends_with("😀 (2).jpg"));
    let no_real_ending = free(&format!("a.{}", "x".repeat(253)), ItemKind::File, &[]);
    assert!(no_real_ending.starts_with("a.x") && no_real_ending.ends_with("x (2)"));
    assert_eq!(check_name(&no_real_ending), Ok(()));
}

#[test]
fn renaming_follows_the_rules() {
    let from = Path::new(r"C:\x\Photo.jpg");
    let to = |name: &str| Ok(Some(Step::Rename { from: from.into(), to: Path::new(r"C:\x").join(name) }));
    assert_eq!(rename_step(from, "Photo.jpg", true), Ok(None));
    assert_eq!(rename_step(from, "photo.JPG", true), to("photo.JPG"), "only letter case");
    assert_eq!(rename_step(from, "other.jpg", false), to("other.jpg"));
    assert_eq!(rename_step(from, "other.jpg", true), Err(OperationError::NameTaken));
    assert_eq!(rename_step(from, "a|b", false), Err(OperationError::ForbiddenCharacter('|')));
    // Each pair has the same capitals in some language, but they are different names for Windows.
    for (old, new) in [("straße", "strasse"), ("ılık", "ilik"), ("ς", "σ"), ("µ", "μ"), ("𐐨", "𐐀")] {
        assert_eq!(rename_step(&Path::new(r"C:\").join(old), new, true), Err(OperationError::NameTaken), "{old}");
    }
    assert!(rename_step(Path::new(r"C:\éжσ"), "ÉЖΣ", true).is_ok());
}

#[test]
fn a_folder_never_goes_into_itself() {
    let items = paths(&[r"C:\data\photos"]);
    for folder in
        [r"C:\data\photos", r"c:\DATA\Photos\2024", r"\\?\C:\data\photos\a", r"C:\data\x\..\photos", "C:/data/photos/a"]
    {
        assert_eq!(check_target(&items, Path::new(folder)), Err(OperationError::IntoItself), "{folder}");
    }
    for folder in [r"C:\data", r"C:\data\photos2", r"D:\data\photos", r"C:\"] {
        assert_eq!(check_target(&items, Path::new(folder)), Ok(()), "{folder}");
    }
}

fn check(items: &[&str], count: u64) -> Vec<Danger> {
    let places = ProtectedPlaces {
        system: paths(&[r"C:\Windows"]),
        programs: paths(&[r"C:\Program Files", r"C:\Program Files (x86)"]),
        user: paths(&[r"C:\Users\someone", r"C:\Users\someone\Documents"]),
    };
    let items = paths(items);
    check_delete(DeleteRequest { items: &items, count, has_bin: true, skip_bin: false }, &places).dangers
}

#[test]
fn dangerous_deletes_are_noticed() {
    for (item, danger) in [
        (r"C:\", Danger::WholeDrive),
        ("E:", Danger::WholeDrive),
        (r"\\?\E:\", Danger::WholeDrive),
        (r"\\server\share\", Danger::WholeDrive),
        (r"c:\windows", Danger::SystemFolder),
        (r"C:\Windows\System32\x.dll", Danger::SystemFolder),
        (r"C:\Windows. ", Danger::SystemFolder),
        (r"C:\Program Files", Danger::ProgramFolder),
        (r"\\?\C:\Program Files (x86)\App", Danger::ProgramFolder),
        (r"C:\Users", Danger::UserFolder),
        (r"C:\Users\Someone", Danger::UserFolder),
        (r"C:\Users\someone\documents\", Danger::UserFolder),
    ] {
        assert!(check(&[r"D:\ok.txt", item], 2).contains(&danger), "{item}");
    }
    assert_eq!(check(&[r"C:\Users\someone\Documents\a.txt", r"C:\Windows.old", r"D:\Windows"], 1_000), []);
    assert_eq!(check(&[r"D:\many"], 1_001), [Danger::ManyItems]);
}

#[test]
fn a_delete_for_good_is_said_before() {
    let items = paths(&[r"E:\a.txt"]);
    for (has_bin, skip_bin, permanent) in [(true, false, false), (true, true, true), (false, false, true)] {
        let request = DeleteRequest { items: &items, count: 1, has_bin, skip_bin };
        assert_eq!(check_delete(request, &ProtectedPlaces::default()).permanent, permanent);
    }
}

fn stamp(kind: ItemKind, seconds: u64) -> Stamp {
    Stamp { kind, size: 1, modified: Some(UNIX_EPOCH + Duration::from_secs(seconds)) }
}

fn conflict(name: &str, incoming: u64, existing: u64) -> Conflict {
    Conflict {
        from: Path::new(r"C:\from").join(name),
        to: Path::new(r"C:\to").join(name),
        incoming: stamp(ItemKind::File, incoming),
        existing: stamp(ItemKind::File, existing),
    }
}

#[test]
fn every_answer_does_what_it_says() {
    for (answer, incoming, decision) in [
        (Answer::Replace, 1, Decision::Replace),
        (Answer::KeepBoth, 1, Decision::KeepBoth),
        (Answer::Skip, 1, Decision::Skip),
        (Answer::NewerOnly, 102, Decision::Replace),
        (Answer::NewerOnly, 101, Decision::Skip),
        (Answer::NewerOnly, 100, Decision::Skip),
        (Answer::NewerOnly, 50, Decision::Skip),
    ] {
        let mut conflicts = Conflicts::new(false);
        let one = conflict("a", incoming, 100);
        assert_eq!(conflicts.found(one.clone(), false), None, "asks and waits");
        assert_eq!(conflicts.question(), Some(&one));
        assert_eq!(conflicts.answer(answer, false), [(one, decision)], "{answer:?} {incoming}");
        assert_eq!(conflicts.waiting(), 0);
        assert_eq!(conflicts.found(conflict("b", 1, 1), false), None, "the next one asks again");
    }
    let mut unknown_date = conflict("a", 200, 100);
    unknown_date.existing.modified = None;
    let mut conflicts = Conflicts::new(false);
    conflicts.found(unknown_date, false);
    assert_eq!(conflicts.answer(Answer::NewerOnly, false)[0].1, Decision::Skip);
}

#[test]
fn same_for_the_rest_covers_waiting_and_later_files() {
    let mut conflicts = Conflicts::new(false);
    conflicts.found(conflict("a", 9, 1), false);
    conflicts.found(conflict("b", 1, 9), false);
    let mut folder_over_file = conflict("c", 9, 1);
    folder_over_file.incoming.kind = ItemKind::Folder;
    conflicts.found(folder_over_file.clone(), false);
    let decisions: Vec<_> = conflicts.answer(Answer::NewerOnly, true).into_iter().map(|(_, what)| what).collect();
    assert_eq!(decisions, [Decision::Replace, Decision::Skip]);
    assert_eq!(conflicts.question(), Some(&folder_over_file), "replacing another kind is asked each time");
    assert_eq!(conflicts.found(conflict("d", 9, 1), false), Some(Decision::Replace));
    assert_eq!(conflicts.found(folder_over_file, false), None);
}

#[test]
fn some_conflicts_need_no_question() {
    let mut copy = Conflicts::new(false);
    assert_eq!(copy.found(conflict("a", 1, 1), true), Some(Decision::SkipIdentical));
    let mut folders = conflict("a", 1, 1);
    (folders.incoming.kind, folders.existing.kind) = (ItemKind::Folder, ItemKind::Folder);
    assert_eq!(copy.found(folders, false), Some(Decision::Merge));
    let mut same_place = conflict("a", 1, 1);
    same_place.to = same_place.from.clone();
    assert_eq!(copy.found(same_place.clone(), true), Some(Decision::KeepBoth));
    assert_eq!(Conflicts::new(true).found(same_place, true), Some(Decision::Skip));
    assert_eq!(copy.answer(Answer::Replace, true), [], "an answer without a question does nothing");
}

#[test]
fn a_folder_is_not_replaced_by_something_inside_it() {
    let mut inner = conflict("a", 9, 1);
    inner.from = inner.to.join("a");
    inner.existing.kind = ItemKind::Folder;
    let mut conflicts = Conflicts::new(false);
    for (answer, decision) in [(Answer::Replace, Decision::KeepBoth), (Answer::NewerOnly, Decision::KeepBoth)] {
        conflicts.found(inner.clone(), false);
        assert_eq!(conflicts.answer(answer, false), [(inner.clone(), decision)]);
    }
    inner.incoming.modified = None;
    conflicts.found(inner.clone(), false);
    assert_eq!(conflicts.answer(Answer::NewerOnly, false), [(inner, Decision::Skip)]);
}

#[test]
fn replacing_removes_the_old_file_last() {
    let one = conflict("a.txt", 1, 1);
    let (from, to, free) = (one.from.clone(), one.to.clone(), ItemPath::from(r"C:\to\a (2).txt"));
    let steps = Conflicts::new(false).steps(&one, Decision::Replace, &free, true);
    assert_eq!(
        steps,
        [
            Step::Copy { from: from.clone(), to: free.clone(), replace: false },
            Step::Recycle { path: to.clone() },
            Step::Rename { from: free.clone(), to: to.clone() },
        ]
    );
    let moving = Conflicts::new(true);
    let steps = moving.steps(&one, Decision::Replace, &free, false);
    assert_eq!(steps, [Step::Move { from: from.clone(), to, replace: true }]);
    assert!(!steps[0].can_undo(), "without a bin it is for good");
    let steps = moving.steps(&one, Decision::KeepBoth, &free, true);
    assert_eq!(steps, [Step::Move { from, to: free.clone(), replace: false }]);
    assert_eq!(moving.steps(&one, Decision::Skip, &free, true), []);
}

#[test]
fn names_that_are_not_text_and_old_dates_survive() {
    use super::journal::{OperationKind, begin, mark_done, plan, undo_plan};
    use std::os::windows::ffi::OsStringExt;
    let store = crate::store::Store::in_memory().unwrap();
    let odd: ItemPath = std::ffi::OsString::from_wide(&[0x43, 0x3A, 0x5C, 0xD800, 0x61]).into();
    let old = Stamp { kind: ItemKind::File, size: 7, modified: Some(UNIX_EPOCH - Duration::from_secs(9)) };
    let operation = begin(&store, OperationKind::New).unwrap();
    let steps = [Step::New { path: odd.clone(), kind: ItemKind::File }];
    let ids = plan(&store, operation, &steps).unwrap();
    mark_done(&store, ids[0], Some(old), None).unwrap();
    let plan = undo_plan(&store, operation).unwrap();
    assert_eq!((plan.steps[0].step.clone(), plan.steps[0].made), (Step::Recycle { path: odd }, Some(old)));
}

#[test]
fn a_full_disk_refuses_the_plan_and_keeps_the_rest() {
    use super::journal::{OperationKind, begin, cut_off, history, mark_done, plan};
    let store = crate::store::Store::in_memory().unwrap();
    let operation = begin(&store, OperationKind::New).unwrap();
    let step = Step::New { path: r"C:\a.txt".into(), kind: ItemKind::File };
    let ids = plan(&store, operation, std::slice::from_ref(&step)).unwrap();
    mark_done(&store, ids[0], None, None).unwrap();
    let limit = |pages: u32| {
        store.connection().pragma_update_and_check(None, "max_page_count", pages, |_| Ok(())).unwrap();
    };
    // SQLite then answers as it does on a full disk.
    limit(1);
    let result = plan(&store, operation, &vec![step; 1_000]);
    assert_eq!(result, Err(OperationError::Store(StoreError::DiskFull)));
    limit(1_000_000);
    assert_eq!(cut_off(&store).unwrap(), []);
    assert_eq!(history(&store, 9).unwrap()[0].steps, 1);
}

#[test]
fn the_history_shows_a_restored_item_by_its_real_name() {
    use super::journal::{OperationKind, begin, history, mark_done, plan};
    let store = crate::store::Store::in_memory().unwrap();
    let operation = begin(&store, OperationKind::Restore).unwrap();
    let step = Step::Restore { bin: r"C:\bin\$R1.txt".into(), to: r"C:\a.txt".into() };
    let ids = plan(&store, operation, &[step]).unwrap();
    mark_done(&store, ids[0], None, None).unwrap();
    assert_eq!(history(&store, 1).unwrap()[0].example, Path::new(r"C:\a.txt"));
}

#[test]
fn names_of_other_systems_become_names_for_windows() {
    for (name, clean) in [
        ("IMG 1.jpg", "IMG 1.jpg"),
        ("a:b/c.jpg", "a_b_c.jpg"),
        ("trip. ", "trip"),
        ("con.jpg", "_con.jpg"),
        ("..", "_"),
        ("", "_"),
        ("a\n.jpg", "a_.jpg"),
    ] {
        assert_eq!(clean_name(name), clean);
        assert_eq!(check_name(&clean_name(name)), Ok(()));
    }
    let long = clean_name(&format!("{}.jpg", "ü".repeat(400)));
    assert!(long.ends_with("ü.jpg") && check_name(&long) == Ok(()));
}

#[test]
fn a_number_comes_off_again() {
    let numbered = keep_both_name("a.jpg", ItemKind::File, &|_| false);
    assert_eq!(without_number(&numbered), "a.jpg");
    for name in ["a.jpg", "a (b).jpg", "a ().jpg", "a(2).jpg", "(2).jpg"] {
        assert_eq!(without_number(name), name);
    }
}

#[test]
fn names_are_compared_as_windows_does() {
    for (a, b) in [("Photo.JPG", "photo.jpg"), ("ÜBER.txt", "über.TXT"), ("a", "a")] {
        assert!(is_same_name(a, b), "{a} {b}");
    }
    for (a, b) in [("straße", "STRASSE"), ("a", "ä"), ("a.txt", "a")] {
        assert!(!is_same_name(a, b), "{a} {b}");
    }
}

#[test]
fn a_new_folder_can_be_several_but_only_inside_the_open_one() {
    use OperationError::*;
    let names = |name: &str| super::names::nested_names(name);
    assert_eq!(names(r"a\b c/d\"), Ok(vec!["a".into(), "b c".into(), "d".into()]));
    assert_eq!(names("one"), Ok(vec!["one".into()]));
    for (name, reason) in [
        (r"..\a", LeavesFolder),
        (r"a\..\b", LeavesFolder),
        (r"a\.", LeavesFolder),
        (r"C:\a", LeavesFolder),
        ("d:", LeavesFolder),
        (r"\a", LeavesFolder),
        (r"\\server\share", LeavesFolder),
        (r"a\\b", EmptyName),
        ("", EmptyName),
        (r"a\nul", ReservedName),
        (r"a\b.", EndsWithDotOrSpace),
        (r"a\b?", ForbiddenCharacter('?')),
    ] {
        assert_eq!(names(name), Err(reason), "{name}");
    }
}

#[test]
fn an_older_version_has_its_date_in_the_name() {
    let name = |name: &str, kind| version_name(name, kind, "2026-12-01 10.05");
    assert_eq!(name("letter.txt", ItemKind::File), "letter (2026-12-01 10.05).txt");
    assert_eq!(name("a.b", ItemKind::Folder), "a.b (2026-12-01 10.05)");
    let long = name(&format!("{}.txt", "a".repeat(251)), ItemKind::File);
    assert!(long.len() == 255 && check_name(&long).is_ok());
}
