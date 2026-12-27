use super::*;
use backend_core::operations::danger::Danger;

fn question(task: AdminTask) -> AdminQuestion {
    AdminQuestion { task, count: 3, bytes: 2048, counted_all: true, replaces: 0, dangers: Vec::new() }
}

fn copy() -> AdminTask {
    AdminTask::Carry { items: vec![(r"D:\a.txt".into(), r"C:\Program Files\a.txt".into())], moving: false }
}

/// Only the words are looked at. Saying yes for real would bring up Windows' own question.
#[test]
fn it_says_beforehand_what_cannot_be_undone() {
    let asked = steps(&question(copy()));
    assert_eq!((asked.len(), asked[0].title.as_str()), (1, "Copy a.txt as administrator?"));
    assert!(asked[0].meaning.contains(t("transfers.ask.admin.no_undo")), "{}", asked[0].meaning);
    let asked = steps(&AdminQuestion { replaces: 2, ..question(copy()) });
    assert!(asked[0].weight == Weight::ForGood && asked[0].meaning.contains('2'));
    let asked = steps(&question(AdminTask::Delete(vec![r"C:\Tools".into()])));
    assert!(asked[0].meaning.contains(t("transfers.ask.no_way_back")));
}

#[test]
fn taking_ownership_explains_itself_and_does_not_say_it_is_for_good() {
    let asked = steps(&AdminQuestion { counted_all: false, ..question(AdminTask::TakeOwnership(r"D:\Old".into())) });
    assert_eq!(asked[0].title, "Become the owner of Old?");
    assert!(asked[0].meaning.contains(t("transfers.ask.admin.take.why")));
    assert!(asked[0].meaning.contains(t("transfers.ask.admin.not_all_seen")));
    assert!(!asked[0].meaning.contains(t("transfers.ask.admin.no_undo")));
}

#[test]
fn folders_of_windows_are_asked_about_twice() {
    let asked = steps(&AdminQuestion { dangers: vec![Danger::SystemFolder], ..question(copy()) });
    assert_eq!(asked.len(), 2);
    assert!(asked[1].weight == Weight::Danger && asked[1].yes == t("transfers.ask.changed.yes"));
}

#[test]
fn a_move_within_one_folder_is_a_new_name() {
    let items = vec![(r"C:\Program Files\a".into(), r"C:\Program Files\b".into())];
    assert_eq!(title(&AdminTask::Carry { items, moving: true }), "Renaming a as administrator");
}
