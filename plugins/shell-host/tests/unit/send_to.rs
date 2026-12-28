use super::*;
use crate::{test_files::Temp, threads::wait_for};

#[test]
fn hidden_files_are_no_places() {
    let folder = Temp::new();
    folder.file("b.txt");
    folder.file("A.txt");
    let hidden = folder.file("desktop.ini");
    std::process::Command::new("attrib").arg("+h").arg(&hidden).status().unwrap();
    let path = folder.0.clone();
    let places = wait_for(move || in_folder(&path)).unwrap();
    let names: Vec<_> = places.iter().map(|place| place.path.file_name().unwrap().to_owned()).collect();
    assert_eq!(names, ["A.txt", "b.txt"]);
    assert!(places.iter().all(|place| place.icon.as_ref().is_some_and(|icon| icon.is_whole(ICON))));
}

#[test]
fn sending_to_a_folder_copies() {
    let folder = Temp::new();
    let files = vec![folder.file("a.txt"), folder.file("b.txt")];
    let to = folder.0.join("to");
    fs::create_dir(&to).unwrap();
    let (sent, place) = (files.clone(), to.clone());
    wait_for(move || send(&sent, &place)).unwrap();
    for name in ["a.txt", "b.txt"] {
        assert!(to.join(name).exists() && folder.0.join(name).exists(), "{name} must be in both");
    }
}

#[test]
fn a_file_that_takes_nothing_says_so() {
    let folder = Temp::new();
    let (file, to) = (folder.file("a.txt"), folder.file("b.txt"));
    let result = wait_for(move || send(&[file], &to));
    assert!(result.is_err(), "{result:?}");
}
