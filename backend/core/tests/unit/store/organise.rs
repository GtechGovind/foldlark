use std::path::Path;

use super::*;
use crate::operations::{
    Step,
    journal::{self, OperationKind},
};

const A: &str = r"C:\t\a.txt";
const B: &str = r"C:\t\b.txt";

fn item(path: &str) -> ToMark {
    (path.into(), ItemKind::File, None)
}

fn tag(store: &Store, name: &str) -> ListId {
    let list = List { id: ListId::NEW, kind: ListKind::Tag, name: name.into(), look: TagLook::default(), search: None };
    store.save_list(&list).unwrap()
}

/// Goes through the journal, as every change of the app does.
fn run(store: &Store, step: Step) {
    let operation = journal::begin(store, OperationKind::Move).unwrap();
    let ids = journal::plan(store, operation, std::slice::from_ref(&step)).unwrap();
    journal::mark_done(store, ids[0], None, None).unwrap();
}

fn rename(from: &str, to: &str) -> Step {
    Step::Rename { from: from.into(), to: to.into() }
}

fn names(store: &Store, path: &str) -> Vec<String> {
    let all = store.organised().unwrap();
    let marks = all.of(Path::new(path)).cloned().unwrap_or_default();
    marks.lists.iter().map(|id| all.list(*id).unwrap().name.clone()).collect()
}

#[test]
fn lists_and_marks_are_saved_and_removed() {
    let store = Store::in_memory().unwrap();
    let (red, blue) = (tag(&store, "red"), tag(&store, "blue"));
    store.mark(&[item(A), item(B)], red, true).unwrap();
    store.mark(&[item(A)], red, true).unwrap();
    store.mark(&[item(&A.to_uppercase())], blue, true).unwrap();
    store.save_note(&item(B), "for Monday").unwrap();
    assert_eq!((names(&store, A), names(&store, B)), (vec!["blue".into(), "red".into()], vec!["red".to_string()]));
    let all = store.organised().unwrap();
    assert_eq!((all.marked.len(), &*all.of(Path::new(B)).unwrap().note), (2, "for Monday"));

    let mut list = all.list(red).unwrap().clone();
    (list.name, list.look) = ("green".into(), TagLook { color: 3, shape: 2 });
    assert_eq!(store.save_list(&list).unwrap(), red);
    assert_eq!(store.organised().unwrap().list(red), Some(&list));

    store.remove_list(red).unwrap();
    // The note keeps the second one.
    assert_eq!((names(&store, A), store.organised().unwrap().marked.len()), (vec!["blue".to_string()], 2));
    store.save_note(&item(B), "").unwrap();
    store.mark(&[item(A)], blue, false).unwrap();
    assert!(store.organised().unwrap().marked.is_empty());
    // An id is never given again.
    assert!(tag(&store, "new").0 > blue.0);
}

#[test]
fn a_saved_search_keeps_its_words_and_folder() {
    let store = Store::in_memory().unwrap();
    let search = Some(LookFor { words: "ext:pdf bill".into(), folder: Some(r"C:\t".into()) });
    let list = List { id: ListId::NEW, kind: ListKind::Search, name: "Bills".into(), look: TagLook::default(), search };
    let id = store.save_list(&list).unwrap();
    assert_eq!(store.organised().unwrap().lists, [List { id, ..list }]);
}

#[test]
fn marks_follow_moves_of_the_item_and_of_folders_around_it() {
    let store = Store::in_memory().unwrap();
    let red = tag(&store, "red");
    store.mark(&[item(r"C:\t\in\a.txt"), item(r"C:\t\in"), item(r"C:\t\inside.txt")], red, true).unwrap();
    run(&store, Step::Move { from: r"C:\t\in".into(), to: r"D:\far\Out".into(), replace: false });
    assert_eq!(names(&store, r"D:\far\out"), ["red"]);
    assert_eq!(names(&store, r"D:\far\out\a.txt"), ["red"]);
    assert_eq!(names(&store, r"C:\t\inside.txt"), ["red"]);
    assert!(names(&store, r"C:\t\in\a.txt").is_empty());
    let all = store.organised().unwrap();
    assert!(all.marked.iter().any(|one| one.path == Path::new(r"D:\far\Out\a.txt")));
}

#[test]
fn swapped_names_keep_their_own_tags() {
    let store = Store::in_memory().unwrap();
    let (red, blue) = (tag(&store, "red"), tag(&store, "blue"));
    store.mark(&[item(A)], red, true).unwrap();
    store.mark(&[item(B)], blue, true).unwrap();
    run(&store, rename(A, r"C:\t\x"));
    run(&store, rename(B, A));
    run(&store, rename(r"C:\t\x", B));
    assert_eq!((names(&store, A), names(&store, B)), (vec!["blue".to_string()], vec!["red".to_string()]));
}

#[test]
fn marks_of_a_deleted_item_wait_until_it_is_back() {
    let store = Store::in_memory().unwrap();
    let red = tag(&store, "red");
    store.mark(&[item(A)], red, true).unwrap();
    run(&store, Step::Recycle { path: r"C:\t".into() });
    assert!(names(&store, A).is_empty());
    assert_eq!(store.organised().unwrap().marked.len(), 1);
    // Something else takes its name, and gets its own tag.
    let blue = tag(&store, "blue");
    store.mark(&[item(A)], blue, true).unwrap();
    assert_eq!(names(&store, A), ["blue"]);
    run(&store, rename(A, B));
    run(&store, Step::Restore { bin: r"C:\$Recycle.Bin\$R1".into(), to: r"C:\t".into() });
    assert_eq!((names(&store, A), names(&store, B)), (vec!["red".to_string()], vec!["blue".to_string()]));
}

#[test]
fn a_new_version_of_an_item_gets_its_marks_and_undo_gives_them_back() {
    let store = Store::in_memory().unwrap();
    let red = tag(&store, "red");
    store.mark(&[item(A)], red, true).unwrap();
    store.save_note(&item(A), "for Monday").unwrap();
    store.copy_marks(Path::new(A), &item(B)).unwrap();
    run(&store, Step::Recycle { path: A.into() });
    run(&store, rename(B, A));
    let note = |store: &Store| store.organised().unwrap().of(Path::new(A)).unwrap().note.clone();
    assert_eq!((names(&store, A), &*note(&store)), (vec!["red".to_string()], "for Monday"));

    run(&store, rename(A, B));
    run(&store, Step::Restore { bin: r"C:\$Recycle.Bin\$R1".into(), to: A.into() });
    run(&store, Step::Recycle { path: B.into() });
    assert_eq!((names(&store, A), &*note(&store)), (vec!["red".to_string()], "for Monday"));
    assert!(names(&store, B).is_empty());

    // Nothing to copy adds nothing.
    let count = store.organised().unwrap().marked.len();
    store.copy_marks(Path::new(r"C:\t\c.txt"), &item(r"C:\t\d.txt")).unwrap();
    assert_eq!(store.organised().unwrap().marked.len(), count);
}

#[test]
fn only_letter_case_changes_nothing_but_the_name() {
    let store = Store::in_memory().unwrap();
    let red = tag(&store, "red");
    store.mark(&[item(A)], red, true).unwrap();
    run(&store, rename(A, r"C:\t\A.TXT"));
    assert_eq!(names(&store, A), ["red"]);
    assert_eq!(store.organised().unwrap().marked[0].path, Path::new(r"C:\t\A.TXT"));
}

#[test]
fn a_place_found_on_the_disk_never_overwrites_a_newer_one() {
    let store = Store::in_memory().unwrap();
    let red = tag(&store, "red");
    store.mark(&[item(A)], red, true).unwrap();
    let before = store.organised().unwrap().marked.remove(0);
    run(&store, rename(A, B));
    let gone = Marked { is_gone: true, ..before.clone() };
    store.found_marked(&[(before, gone)]).unwrap();
    assert_eq!(names(&store, B), ["red"]);
    let before = store.organised().unwrap().marked.remove(0);
    let identity = Some(Identity { volume: u64::MAX, number: [7; 16] });
    let now = Marked { path: r"C:\u\c.txt".into(), identity, ..before.clone() };
    store.found_marked(&[(before, now.clone())]).unwrap();
    assert_eq!(store.organised().unwrap().marked, [now]);
}
