use std::{cell::Cell, fs};

use super::*;
use crate::folders::test_folder::TestFolder;

#[test]
fn the_fingerprint_is_the_one_everybody_knows() {
    let folder = TestFolder::new();
    let file = folder.0.join("a");
    fs::write(&file, "abc").unwrap();
    let known = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    assert_eq!(hex(&fingerprint(&file, &|| false, &mut |_| {}).unwrap()), known);
    assert_eq!(hex(&quick_fingerprint(&file).unwrap()), known);
}

#[test]
fn a_quick_look_sees_both_ends_and_the_whole_look_the_middle() {
    let folder = TestFolder::new();
    let make = |name: &str, change: Option<usize>| {
        let mut bytes = vec![7_u8; 3 * PIECE];
        if let Some(at) = change {
            bytes[at] = 8;
        }
        fs::write(folder.0.join(name), bytes).unwrap();
        folder.0.join(name)
    };
    let same = make("same", None);
    let (start, middle, end) = (make("1", Some(0)), make("2", Some(PIECE)), make("3", Some(3 * PIECE - 1)));
    let quick = |path| quick_fingerprint(path).unwrap();
    assert!(quick(&same) != quick(&start) && quick(&same) != quick(&end) && quick(&same) == quick(&middle));
    let count = Cell::new(0);
    let whole = |path| fingerprint(path, &|| false, &mut |bytes| count.set(count.get() + bytes)).unwrap();
    assert_ne!(whole(&same), whole(&middle));
    assert_eq!(count.get(), 6 * PIECE as u64);
    assert_eq!(fingerprint(&same, &|| true, &mut |_| {}), Err(OperationError::Cancelled));
}

#[test]
fn quick_is_enough_exactly_when_everything_was_read() {
    let folder = TestFolder::new();
    let file = folder.0.join("a");
    let mut bytes = vec![7_u8; 2 * END as usize];
    fs::write(&file, &bytes).unwrap();
    let before = quick_fingerprint(&file).unwrap();
    assert!(is_quick_enough(2 * END) && !is_quick_enough(2 * END + 1));
    for at in [END as usize - 1, END as usize] {
        bytes[at] = 8;
        fs::write(&file, &bytes).unwrap();
        assert_ne!(quick_fingerprint(&file).unwrap(), before);
        bytes[at] = 7;
    }
}

#[test]
fn nobody_can_change_or_delete_a_held_file() {
    let folder = TestFolder::new();
    let file = folder.0.join("a");
    fs::write(&file, "abc").unwrap();
    let held = hold(&file).unwrap();
    assert!(
        fs::remove_file(&file).is_err()
            && fs::write(&file, "x").is_err()
            && fs::rename(&file, folder.0.join("b")).is_err()
    );
    assert_eq!(fs::read(&file).unwrap(), b"abc");
    drop(held);
    fs::remove_file(&file).unwrap();
}

#[test]
fn checksums_are_the_known_ones() {
    let folder = TestFolder::new();
    let file = folder.0.join("a");
    fs::write(&file, "abc").unwrap();
    let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    assert_eq!(checksum(&file, &|| false).unwrap(), abc);
    fs::write(&file, "").unwrap();
    let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    assert_eq!(checksum(&file, &|| false).unwrap(), empty);
    // Longer than one part.
    fs::write(&file, vec![b'a'; 1_000_000]).unwrap();
    let million = "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0";
    assert_eq!(checksum(&file, &|| false).unwrap(), million);
    assert_eq!(checksum(&file, &|| true), Err(OperationError::Cancelled));
    assert_eq!(checksum(&folder.0.join("gone"), &|| false), Err(OperationError::NotFound));
}
