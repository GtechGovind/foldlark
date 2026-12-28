use std::fs;

use backend_core::{
    operations::pictures::{PictureFormat, Turn},
    organise::{List, ListId, ListKind, TagLook},
};

use super::super::{Task, test_place::Place};
use super::*;
use crate::organise::Organise;

/// A picture of `width` by 1 pixels without any compression.
fn bmp(width: u32) -> Vec<u8> {
    let row = (width * 3).next_multiple_of(4);
    let mut bytes = b"BM".to_vec();
    for number in [54 + row, 0, 54, 40, width, 1, 1 | 24 << 16, 0, row, 0, 0, 0, 0] {
        bytes.extend(number.to_le_bytes());
    }
    bytes.extend(vec![200; row as usize]);
    bytes
}

fn place(names: &[&str]) -> (Place, Vec<PathBuf>) {
    let place = Place::new();
    place.folder("in");
    let paths: Vec<_> = names.iter().map(|name| place.path(&format!("in/{name}"))).collect();
    paths.iter().for_each(|path| fs::write(path, bmp(8)).unwrap());
    (place, paths)
}

fn names(place: &Place) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(place.path("in"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn new_files_lie_beside_the_old_ones_and_undo_takes_them_away() {
    let (place, mut items) = place(&["a.bmp", "b.bmp"]);
    // One is broken, and the others go on.
    fs::write(place.path("in/broken.bmp"), "no picture").unwrap();
    items.insert(1, place.path("in/broken.bmp"));
    place.file("in/b.jpg", "another file");
    let change = PictureChange { format: Some(PictureFormat::Jpeg), turn: Turn::Right, ..PictureChange::default() };
    let ran = place.run(Task::Pictures { items: items.clone(), change, replace: false });
    assert_eq!((ran.summary.done, ran.summary.failed), (2, 1));
    assert_eq!((ran.failures[0].path.clone(), ran.failures[0].code), (items[1].clone(), "damaged_picture"));
    assert_eq!(names(&place), ["a.bmp", "a.jpg", "b (2).jpg", "b.bmp", "b.jpg", "broken.bmp"]);
    assert_eq!(place.read("in/b.jpg"), "another file");
    assert_eq!(place.run(Task::Undo(None)).summary.done, 2);
    assert_eq!(names(&place), ["a.bmp", "b.bmp", "b.jpg", "broken.bmp"]);
}

#[test]
fn a_picture_that_would_stay_the_same_is_left_alone() {
    let (place, items) = place(&["a.bmp"]);
    let change = PictureChange { longest: Some(100), ..PictureChange::default() };
    let ran = place.run(Task::Pictures { items, change, replace: false });
    assert_eq!((ran.summary.done, ran.summary.identical, ran.summary.failed), (0, 1, 0));
    assert_eq!(names(&place), ["a.bmp"]);
}

#[test]
fn without_a_recycle_bin_no_picture_is_replaced() {
    let (place, items) = place(&["a.bmp"]);
    let change = PictureChange { turn: Turn::Half, ..PictureChange::default() };
    let ran = place.run(Task::Pictures { items, change, replace: true });
    assert_eq!(ran.failures[0].code, NO_BIN);
    assert_eq!(fs::read(place.path("in/a.bmp")).unwrap(), bmp(8));
    assert_eq!(names(&place), ["a.bmp"]);
}

#[test]
fn endings_change_only_when_they_have_to() {
    let ending = |name: &str, new| with_ending(Path::new(name), new).to_string_lossy().into_owned();
    assert_eq!(ending("a.JPEG", "jpg"), "a.JPEG");
    assert_eq!(ending("a.b.png", "jpg"), "a.b.jpg");
    assert_eq!(ending("scan.tiff", "tif"), "scan.tiff");
}

#[test]
fn a_replaced_picture_keeps_its_tag_and_undo_brings_it_back() {
    for format in [None, Some(PictureFormat::Png)] {
        let place = Place::with_bin();
        place.folder("in");
        let old = place.path("in/a.bmp");
        fs::write(&old, bmp(8)).unwrap();
        let organise = Organise::new(&place.operations.shared);
        let list =
            List { id: ListId::NEW, kind: ListKind::Tag, name: "red".into(), look: TagLook::default(), search: None };
        let red = organise.save_list(list, vec![old.clone()]).unwrap().next_blocking().unwrap().unwrap();
        let is_red = |path: &Path| organise.now().of(path).is_some_and(|marks| marks.lists == [red]);

        let change = PictureChange { turn: Turn::Half, format, ..PictureChange::default() };
        let ran = place.run(Task::Pictures { items: vec![old.clone()], change, replace: true });
        assert_eq!((ran.summary.done, ran.summary.failed), (1, 0));
        let new = if format.is_some() { place.path("in/a.png") } else { old.clone() };
        assert!(new.exists() && is_red(&new), "{format:?}");
        assert_eq!(names(&place).len(), 1);

        assert_eq!(place.run(Task::Undo(None)).summary.failed, 0);
        assert_eq!(names(&place), ["a.bmp"]);
        assert!(is_red(&old), "{format:?} after undo");
    }
}
