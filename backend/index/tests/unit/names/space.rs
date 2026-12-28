use super::*;
use crate::drive::list::{CLOSED, CLOUD_ONLY, Entry, FOLDER};

fn add(names: &mut Names, parent: u32, name: &str, size: u64, flags: u8) -> u32 {
    names.add(parent, &Entry { name: name.into(), size, modified: 7, flags, file: 0 }).unwrap()
}

fn root() -> &'static Path {
    Path::new("R:\\")
}

#[test]
fn the_largest_parts_and_files_come_first() {
    let mut names = Names::new();
    let films = add(&mut names, ROOT, "films", 0, FOLDER);
    let old = add(&mut names, films, "old", 0, FOLDER);
    add(&mut names, old, "a.mkv", 5_000_000_000, 0);
    add(&mut names, films, "b.mkv", 40, 0);
    add(&mut names, films, "cloud.mkv", 9_000_000_000, CLOUD_ONLY);
    add(&mut names, ROOT, "note.txt", 70, 0);
    add(&mut names, ROOT, "link", 0, FOLDER | CLOSED);
    let found = space(&names, root(), ROOT, 2, &|| false).unwrap();
    let parts: Vec<_> = found.parts.iter().map(|part| (part.path.to_str().unwrap(), part.total.bytes)).collect();
    assert_eq!(parts, [("R:\\films", 5_000_000_040), ("R:\\note.txt", 70)]);
    let files: Vec<_> = found.largest.iter().map(|file| (file.path.to_str().unwrap(), file.rank)).collect();
    assert_eq!(files, [("R:\\films\\old\\a.mkv", 5_000_000_000), ("R:\\note.txt", 70)]);
    assert_eq!((found.total.bytes, found.total.files), (5_000_000_110, 4));

    let inside = space(&names, root(), films, 9, &|| false).unwrap();
    assert_eq!(inside.parts.len(), 3);
    assert_eq!(inside.total.bytes, 5_000_000_040);
    assert_eq!(space(&names, root(), ROOT, 2, &|| true), None);
}

#[test]
fn a_file_with_names_in_two_parts_counts_once_in_the_whole() {
    let mut names = Names::new();
    let (a, b) = (add(&mut names, ROOT, "a", 0, FOLDER), add(&mut names, ROOT, "b", 0, FOLDER));
    let (first, second) = (add(&mut names, a, "x", 100, 0), add(&mut names, b, "y", 100, 0));
    names.set_links(vec![(4, first), (4, second)]);
    let found = space(&names, root(), ROOT, 9, &|| false).unwrap();
    assert_eq!(found.total.bytes, 100);
    assert!(found.parts.iter().all(|part| part.total.bytes == 100) && found.largest.len() == 1);
}

#[test]
fn only_folders_without_any_file_are_empty() {
    let mut names = Names::new();
    let empty = |names: &Names, skip: &[u32]| {
        let found = empty_folders(names, root(), ROOT, skip, 9, &|| false).unwrap();
        found.iter().map(|path| path.to_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    let top = add(&mut names, ROOT, "top", 0, FOLDER);
    let nested = add(&mut names, top, "nested", 0, FOLDER);
    add(&mut names, nested, "deep", 0, FOLDER);
    // Looks empty in most programs, and is not.
    let secret = add(&mut names, top, "secret", 0, FOLDER);
    add(&mut names, secret, "desktop.ini", 0, HIDDEN);
    let full = add(&mut names, ROOT, "full", 0, FOLDER);
    add(&mut names, full, "file", 0, 0);
    let unread = add(&mut names, ROOT, "unread", 0, FOLDER);
    names.set_unread(unread, true);
    add(&mut names, ROOT, "link", 0, FOLDER | CLOSED);
    add(&mut names, ROOT, "hidden", 0, FOLDER | HIDDEN);
    let program = add(&mut names, ROOT, "program", 0, FOLDER);
    add(&mut names, program, "cache", 0, FOLDER);
    assert_eq!(empty(&names, &[]), ["R:\\program", "R:\\top\\nested"]);
    assert_eq!(empty(&names, &[program]), ["R:\\top\\nested"]);
    // A file that comes anywhere below takes it out of the list.
    add(&mut names, nested, "new", 1, HIDDEN);
    assert_eq!(empty(&names, &[program]), ["R:\\top\\nested\\deep"]);
}
