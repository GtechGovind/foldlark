use super::super::{Task, test_place::Place};
use super::*;

/// A file of 2,500,000 bytes that differ from place to place.
fn place() -> (Place, PathBuf, Vec<u8>) {
    let place = Place::new();
    let bytes: Vec<u8> = (0..2_500_000_u32).map(|at| (at.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
    let file = place.folder("in").join("a.bin");
    fs::write(&file, &bytes).unwrap();
    (place, file, bytes)
}

fn names(place: &Place) -> Vec<String> {
    look::children(&place.path("in")).unwrap().iter().map(|name| name.to_str().unwrap().to_owned()).collect()
}

const PARTS: [&str; 5] = ["a.bin", "a.bin.001", "a.bin.002", "a.bin.003", "a.bin.sha256"];

#[test]
fn a_file_comes_back_the_same_and_undo_takes_the_parts_away() {
    let (place, file, bytes) = place();
    let split = place.run(Task::Split { item: file.clone(), size: 1_000_000 }).summary;
    assert_eq!((split.done, split.made), (1, Some(place.path("in/a.bin.001"))));
    assert_eq!(names(&place), PARTS);
    assert_eq!(fs::read(place.path("in/a.bin.003")).unwrap(), bytes[2_000_000..]);

    // The old file is still there, so the new one gets a number.
    let joined = place.run(Task::Join(place.path("in/a.bin.001"))).summary;
    assert_eq!((joined.done, joined.unchecked), (1, false));
    assert_eq!(fs::read(place.path("in/a (2).bin")).unwrap(), bytes);
    assert_eq!(place.run(Task::Undo(None)).summary.done, 1);
    assert_eq!(names(&place), PARTS);
    assert_eq!(place.run(Task::Undo(None)).summary.done, 4);
    assert_eq!(names(&place), ["a.bin"]);
}

#[test]
fn a_damaged_or_missing_part_gives_no_file() {
    let (place, file, bytes) = place();
    place.run(Task::Split { item: file.clone(), size: 1_000_000 });
    fs::remove_file(&file).unwrap();
    let join = || {
        let ran = place.run(Task::Join(place.path("in/a.bin.001")));
        (ran.summary, ran.failures.first().map(|failure| failure.code))
    };
    let second = place.path("in/a.bin.002");
    let part = fs::read(&second).unwrap();
    let mut damaged = part.clone();
    damaged[5] ^= 1;
    fs::write(&second, &damaged).unwrap();
    assert_eq!(join().1, Some("wrong_checksum"));
    fs::remove_file(&second).unwrap();
    assert_eq!(join().1, Some("part_missing"));
    assert_eq!(names(&place), ["a.bin.001", "a.bin.003", "a.bin.sha256"]);

    // Without the list it is joined, and the user hears that nobody checked it.
    fs::write(&second, &part).unwrap();
    fs::remove_file(place.path("in/a.bin.sha256")).unwrap();
    let (summary, failure) = join();
    assert_eq!((summary.done, summary.unchecked, failure), (1, true, None));
    assert_eq!(fs::read(&file).unwrap(), bytes);
}

#[test]
fn nothing_is_replaced_and_a_bad_size_is_told() {
    let (place, file, _) = place();
    let code = |item: &Path, size| place.run(Task::Split { item: item.to_owned(), size }).failures[0].code;
    place.file("in/a.bin.002", "mine");
    assert_eq!(code(&file, 1_000_000), "parts_exist");
    assert_eq!(place.read("in/a.bin.002"), "mine");
    assert_eq!(code(&file, 2_500_000), "too_small");
    assert_eq!(code(&file, 100), "too_many_parts");
    assert_eq!(code(&place.path("in"), 100), "not_a_file");
    let failed = place.run(Task::Join(file)).failures[0].code;
    assert_eq!(failed, "not_a_part");
    // Someone writes to it right now.
    let writer = OpenOptions::new().append(true).open(place.path("in/a.bin")).unwrap();
    fs::remove_file(place.path("in/a.bin.002")).unwrap();
    assert_eq!(code(&place.path("in/a.bin"), 1_000_000), "in_use");
    drop(writer);
    assert_eq!(names(&place), ["a.bin"]);
}
