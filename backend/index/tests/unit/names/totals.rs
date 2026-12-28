use super::*;
use crate::{
    drive::list::{Entry, FOLDER},
    names::ROOT,
};
use std::path::Path;

fn add(names: &mut Names, parent: u32, name: &str, size: u64, flags: u8) -> u32 {
    names.add(parent, &Entry { name: name.into(), size, modified: 7, flags, file: 0 }).unwrap()
}

fn sum(names: &Names, path: &str, on_disk: bool) -> (u64, u64, bool) {
    let total = total(names, names.find(Path::new(path)).unwrap(), on_disk, &|| false).unwrap();
    (total.bytes, total.files, total.is_partial)
}

#[test]
fn a_file_with_two_names_counts_once_in_each_folder_that_holds_it() {
    let mut names = Names::new();
    let top = add(&mut names, ROOT, "top", 0, FOLDER);
    let a = add(&mut names, top, "a", 0, FOLDER);
    let b = add(&mut names, top, "b", 0, FOLDER);
    let first = add(&mut names, a, "same", 5_000_000_000, 0);
    let second = add(&mut names, b, "same too", 5_000_000_000, 0);
    let own = add(&mut names, b, "own", 3, 0);
    names.set_links(vec![(9, first), (9, second), (4, own)]);
    assert_eq!(sum(&names, "top\\a", false), (5_000_000_000, 1, false));
    assert_eq!(sum(&names, "top\\b", false), (5_000_000_003, 2, false));
    assert_eq!(sum(&names, "top", false), (5_000_000_003, 2, false));

    // Packing gives every entry a new number, and the two stay one file.
    names.remove(b, &[own]);
    let packed = names.compact();
    assert_eq!(sum(&packed, "top", false), (5_000_000_000, 1, false));
    // One name less, and the other is an ordinary file.
    names.remove(a, &[first]);
    assert_eq!(sum(&names, "top", false), (5_000_000_000, 1, false));
}

#[test]
fn what_could_not_be_read_makes_a_total_partial_and_a_link_does_not() {
    let mut names = Names::new();
    let top = add(&mut names, ROOT, "top", 0, FOLDER);
    let secret = add(&mut names, top, "secret", 0, FOLDER);
    let links = add(&mut names, ROOT, "links", 0, FOLDER);
    add(&mut names, links, "elsewhere", 0, FOLDER | CLOSED);
    let cloud = add(&mut names, ROOT, "cloud", 0, FOLDER);
    add(&mut names, cloud, "not listed", 0, FOLDER | CLOSED | CLOUD_ONLY);
    names.set_unread(secret, true);
    assert!(sum(&names, "top", false).2 && sum(&names, "top\\secret", false).2);
    assert!(!sum(&names, "links", false).2);
    assert!(sum(&names, "cloud", false).2);

    // The list of the folder above does not know that, and must not take it away.
    let listed = Entry { name: "secret".into(), size: 0, modified: 8, flags: FOLDER, file: 0 };
    names.update(secret, &listed);
    assert!(names.is_same(secret, &listed) && names.is_unread(secret));
    names.set_unread(secret, false);
    assert!(!sum(&names, "top", false).2);
}

#[test]
fn a_file_in_the_cloud_has_a_size_but_takes_no_room() {
    let mut names = Names::new();
    let top = add(&mut names, ROOT, "top", 0, FOLDER);
    add(&mut names, top, "here", 10, 0);
    add(&mut names, top, "there", 90, CLOUD_ONLY);
    assert_eq!(sum(&names, "top", false), (100, 2, false));
    assert_eq!(sum(&names, "top", true), (10, 2, false));
}

#[test]
fn it_stops_when_told() {
    let mut names = Names::new();
    for number in 0..5000 {
        add(&mut names, ROOT, &number.to_string(), 1, 0);
    }
    assert_eq!(total(&names, ROOT, false, &|| true), None);
}
