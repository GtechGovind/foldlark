use super::*;
use crate::folders::test_folder::TestFolder;
use std::{
    fs,
    os::windows::fs::{MetadataExt, symlink_dir},
};

#[test]
fn every_entry_has_its_facts_and_names_of_one_file_share_a_number() {
    let folder = TestFolder::new();
    let first = folder.file("first.txt");
    fs::hard_link(&first, folder.0.join("second.txt")).unwrap();
    folder.file("other. ");
    fs::create_dir(folder.0.join("inside")).unwrap();

    let entries = read_entries(&folder.0).unwrap();
    let find = |name: &str| entries.iter().find(|entry| entry.name == name).unwrap();
    assert_eq!(entries.len(), 4);
    assert_eq!(find("first.txt").size, 4);
    assert_eq!(find("first.txt").modified, fs::metadata(&first).unwrap().last_write_time());
    assert_ne!(find("first.txt").file, 0);
    assert_eq!(find("first.txt").file, find("second.txt").file);
    assert_ne!(find("first.txt").file, find("other. ").file);
    assert!(!find("inside").is_link && find("inside").attributes & 0x10 != 0);
}

#[test]
fn a_link_to_a_folder_is_told_apart() {
    let folder = TestFolder::new();
    fs::create_dir(folder.0.join("target")).unwrap();
    // Without developer mode Windows may refuse to make one. A junction is the same kind of thing.
    if symlink_dir("target", folder.0.join("link")).is_err() {
        let plain = |name: &str| folder.0.join(name).to_string_lossy().trim_start_matches(r"\\?\").to_owned();
        let mut made = std::process::Command::new("cmd");
        made.args(["/c", "mklink", "/J", &plain("link"), &plain("target")]);
        assert!(made.output().unwrap().status.success());
    }
    let entries = read_entries(&folder.0).unwrap();
    assert!(entries.iter().all(|entry| entry.is_link == (entry.name == "link")));
}

#[test]
fn an_empty_folder_a_missing_one_and_a_file() {
    let folder = TestFolder::new();
    assert!(read_entries(&folder.0).unwrap().is_empty());
    assert_eq!(read_entries(&folder.0.join("missing")).err(), Some(FolderError::NotFound));
    assert_eq!(read_entries(&folder.file("a.txt")).err(), Some(FolderError::NotAFolder));
}
