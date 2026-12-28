use std::path::Path;

use super::*;
use crate::items::ItemKind;

fn tag(id: i64, name: &str, color: u8, shape: u8) -> List {
    List { id: ListId(id), kind: ListKind::Tag, name: name.into(), look: TagLook { color, shape }, search: None }
}

pub(crate) fn marked(id: i64, path: &str, lists: &[i64], note: &str) -> Marked {
    Marked {
        id: MarkId(id),
        path: path.into(),
        kind: ItemKind::File,
        identity: None,
        is_gone: false,
        note: note.into(),
        lists: lists.iter().copied().map(ListId).collect(),
    }
}

#[test]
fn names_are_cleaned_and_never_double() {
    let all = [tag(1, "Work", 0, 0), List { kind: ListKind::Collection, ..tag(2, "Trip", 0, 0) }];
    let check = |name: &str, own| check_name(name, ListKind::Tag, own, &all);
    assert_eq!(check("  To   do\n", None), Ok("To do".into()));
    assert_eq!(check(" \t", None), Err(ListProblem::EmptyName));
    assert_eq!(check(&"é".repeat(60), None), Ok("é".repeat(60)));
    assert_eq!(check(&"é".repeat(61), None), Err(ListProblem::NameTooLong));
    assert_eq!(check("WORK", None), Err(ListProblem::NameTaken));
    // Its own name in capitals, and the name of another kind.
    assert_eq!(check("WORK", Some(ListId(1))), Ok("WORK".into()));
    assert_eq!(check("Trip", None), Ok("Trip".into()));
}

#[test]
fn a_new_tag_looks_like_no_other_until_all_looks_are_used() {
    let mut all = Vec::new();
    for id in 0..i64::from(COLORS) * i64::from(SHAPES) {
        let look = next_look(&all);
        assert!(!all.iter().any(|list: &List| list.look == look), "{look:?} came twice");
        all.push(tag(id, "", look.color, look.shape));
    }
    // The first tags differ in colour already.
    assert!((0..usize::from(COLORS)).all(|at| all[at].look.color == at as u8));
    let again = next_look(&all);
    assert!(again.color < COLORS && again.shape < SHAPES);
}

#[test]
fn rows_find_their_marks_whatever_way_the_path_is_written() {
    let lists = vec![tag(1, "work", 0, 0), tag(2, "Home", 1, 0)];
    let mut gone = marked(3, r"C:\a\gone.txt", &[1], "");
    gone.is_gone = true;
    let all =
        Organised::new(lists, vec![marked(1, r"C:\A\One.txt", &[1, 2], "hello"), marked(2, r"C:\", &[1], ""), gone]);
    // Lists come by name, with capitals and small letters alike.
    assert_eq!(all.lists.iter().map(|list| list.name.as_str()).collect::<Vec<_>>(), ["Home", "work"]);
    let marks = all.of(Path::new(r"\\?\c:\a\ONE.TXT")).unwrap();
    assert_eq!((marks.lists.as_slice(), &*marks.note), ([ListId(2), ListId(1)].as_slice(), "hello"));
    assert_eq!(all.inside(Path::new(r"c:\a\")).unwrap().len(), 1);
    assert!(all.inside(Path::new(r"C:\b")).is_none());
    assert!(all.of(Path::new(r"C:\a\gone.txt")).is_none());
    assert_eq!(all.items_of(ListId(1)).count(), 2);
}

#[test]
fn a_note_is_trimmed_and_not_endless() {
    assert_eq!(check_note("  a\nb \n"), Ok("a\nb"));
    assert_eq!(check_note(&"a".repeat(20_001)), Err(NoteTooLong));
}
