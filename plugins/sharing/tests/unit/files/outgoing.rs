use std::fs;

use super::*;
use crate::test_place::{TestPlace, noise};

fn go_on() -> bool {
    false
}

#[test]
fn a_file_gives_what_was_promised_also_when_it_changes() {
    let place = TestPlace::new("outgoing");
    let bytes = noise(1, 100_000);
    let path = place.write("a.bin", &bytes);
    let files = look(std::slice::from_ref(&path), &go_on).unwrap();
    assert_eq!((files[0].name.as_str(), files[0].size, total(&files)), ("a.bin", 100_000, 100_000));

    // Grown: the rest is left out.
    fs::write(&path, [&bytes[..], b"more"].concat()).unwrap();
    let mut read = Vec::new();
    files[0].open().unwrap().read_to_end(&mut read).unwrap();
    assert!(read == bytes);
    read.clear();
    files[0].open_at(99_990).unwrap().unwrap().read_to_end(&mut read).unwrap();
    assert!(read == bytes[99_990..]);

    // Shorter: an error, and never a file that looks whole.
    fs::write(&path, b"short").unwrap();
    assert!(files[0].open().unwrap().read_to_end(&mut Vec::new()).is_err());
}

#[test]
fn what_cannot_be_sent_is_said_before_the_start() {
    let place = TestPlace::new("missing");
    assert_eq!(look(&[place.join("gone.txt")], &go_on).unwrap_err(), "not_found");
    assert_eq!(look(&vec![place.join("x"); 1001], &go_on).unwrap_err(), "too_many");
    place.write("folder/inside.txt", b"x");
    assert_eq!(look(&[place.join("folder")], &|| true).unwrap_err(), "stopped");
}
