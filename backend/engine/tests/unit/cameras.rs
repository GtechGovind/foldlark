use std::fs;

use super::*;
use crate::operations::What;

#[test]
fn a_look_counts_what_is_new_and_what_is_here() {
    let root = std::env::temp_dir().join(format!("engine-cameras-{}", std::process::id()));
    let (card, to) = (root.join("card"), root.join("photos"));
    fs::create_dir_all(card.join("DCIM")).unwrap();
    fs::create_dir_all(&to).unwrap();
    for (name, text) in [("1.jpg", "one"), ("2.jpg", "two"), ("3.jpg", "three"), ("note.txt", "no photo")] {
        fs::write(card.join("DCIM").join(name), text).unwrap();
    }
    fs::copy(card.join(r"DCIM\1.jpg"), to.join("1.jpg")).unwrap();
    fs::write(to.join("2.jpg"), "old").unwrap();
    let old = std::time::SystemTime::UNIX_EPOCH;
    fs::File::options().write(true).open(to.join("2.jpg")).unwrap().set_modified(old).unwrap();
    fs::write(to.join("~foldlark-1.part"), "another import").unwrap();

    let import = Import { from: Source::Card(card), what: What::New { undated: "none".into() }, to: to.clone() };
    let running = Cameras.look(import.clone()).unwrap();
    let mut last = OnCamera::default();
    while let Some(found) = running.next_blocking() {
        last = found.unwrap();
    }
    assert_eq!(last, OnCamera { new: 1, new_size: 5, here: 1, unsure: 1, is_done: true });
    assert!(to.join("~foldlark-1.part").exists(), "a look removes nothing");

    let gone = Import { from: Source::Card(root.join("gone")), ..import };
    assert_eq!(Cameras.look(gone).unwrap().next_blocking(), Some(Err("drive_gone")));
    fs::remove_dir_all(&root).unwrap();
}

/// Only asks Windows, so it works with and without a camera.
#[test]
fn the_list_of_cameras_comes_and_a_phone_that_is_gone_is_an_error() {
    assert!(Cameras.watch().unwrap().next_blocking().is_some());
    let phone = Phone { id: "none".into(), name: String::new() };
    assert_eq!(Cameras.inside(phone, None).unwrap().next_blocking(), Some(Err("drive_gone")));
}
