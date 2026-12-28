use super::*;
use crate::drive::list::{Entry, FOLDER};

fn note(what: What, path: &str, when: u32) -> Note {
    Note { what, path: path.into(), old: None, is_folder: false, when, unwatched: false }
}

#[test]
fn it_is_read_back_as_it_was_written_and_damage_is_refused() {
    let mut journal = Journal { since: 5, ..Journal::default() };
    journal.add(note(What::Added, "a\\Größe.txt", 6));
    journal.add(Note { old: Some("old".into()), is_folder: true, ..note(What::Renamed, "new", 7) });
    journal.add(Note { unwatched: true, ..note(What::Deleted, "gone", 8) });
    let mut bytes = Vec::new();
    journal.write(&mut bytes);
    let mut rest = bytes.as_slice();
    assert_eq!(Journal::read(&mut rest), Some(journal));
    assert!(rest.is_empty());
    for length in 0..bytes.len() {
        assert_eq!(Journal::read(&mut &bytes[..length]), None);
    }
}

#[test]
fn the_oldest_is_forgotten_and_the_start_moves_with_it() {
    let mut journal = Journal { since: 1, ..Journal::default() };
    for number in 0..MOST as u32 + 2 {
        journal.add(note(What::Added, &number.to_string(), 10 + number));
    }
    assert_eq!((journal.notes.len(), journal.since), (MOST, 11));
}

#[test]
fn the_same_news_twice_is_written_once() {
    let mut journal = Journal::default();
    for (what, when) in [(What::Added, 1), (What::Added, 2), (What::Deleted, 3), (What::Added, 4)] {
        journal.add(note(what, "a", when));
    }
    assert_eq!(journal.notes.iter().map(|note| note.when).collect::<Vec<_>>(), [1, 3, 4]);
}

#[test]
fn only_what_fits_the_time_is_found() {
    let mut names = Names::new();
    names.journal.add(note(What::Added, "Work\\a", 1));
    names.journal.add(note(What::Added, "Workshop\\b", 5));
    names.journal.add(note(What::Added, "work\\deep\\c", 6));
    names.journal.add(Note { old: Some("Work\\d".into()), ..note(What::Renamed, "d", 7) });
    let find = |since, limit| {
        let (found, more) = newest(&names, Path::new("R:\\"), since, limit);
        (found.iter().map(|changed| changed.path.display().to_string()).collect::<Vec<_>>(), more)
    };
    let all = ["R:\\d", "R:\\work\\deep\\c", "R:\\Workshop\\b", "R:\\Work\\a"].map(String::from).to_vec();
    assert_eq!(find(0, 9), (all.clone(), false));
    assert_eq!(find(0, 2), (all[..2].to_vec(), true));
    assert_eq!(find(5, 9), (all[..3].to_vec(), false));
}

#[test]
fn work_of_programs_is_quiet() {
    let mut names = Names::new();
    let mut add = |parent, name: &str, flags| {
        names.add(parent, &Entry { name: name.into(), size: 0, modified: 0, flags, file: 0 }).unwrap()
    };
    let windows = add(ROOT, "Windows", FOLDER);
    let temp = add(windows, "Temp", FOLDER);
    let hidden = add(ROOT, "AppData", FOLDER | HIDDEN);
    let docs = add(ROOT, "Docs", FOLDER);
    let own = add(docs, "Windows", FOLDER);
    assert!(is_quiet(&names, temp, b"", 0) && is_quiet(&names, hidden, b"", 0));
    assert!(is_quiet(&names, docs, b"", HIDDEN) && is_quiet(&names, ROOT, b"$winreagent", 0));
    assert!(!is_quiet(&names, own, b"", 0) && !is_quiet(&names, ROOT, b"", 0));
}
