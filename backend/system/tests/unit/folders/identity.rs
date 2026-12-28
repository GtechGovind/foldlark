use std::fs;

use super::*;
use crate::folders::test_folder::TestFolder;

#[test]
fn the_number_stays_through_a_rename_and_a_move_and_finds_the_item() {
    let folder = TestFolder::new();
    let (old, new) = (folder.0.join("a.txt"), folder.0.join("in").join("b.txt"));
    fs::write(&old, "one").unwrap();
    fs::create_dir(folder.0.join("in")).unwrap();
    let before = identify(&old).unwrap();
    assert_eq!((before.kind, before.names), (ItemKind::File, 1));
    // The test folder can be on a drive without numbers. Then there is nothing to find.
    let Some(identity) = before.identity else { return };
    fs::rename(&old, &new).unwrap();
    fs::write(&old, "another").unwrap();
    assert_eq!(identify(&new).unwrap().identity, Some(identity));
    assert_ne!(identify(&old).unwrap().identity, Some(identity));
    let short = Path::new(old.to_str().unwrap().trim_start_matches(r"\\?\"));
    let Whereabouts::At(found) = find_by_identity(identity, short) else { panic!("it is still there") };
    assert!(!found.to_str().unwrap().starts_with(r"\\?\"));
    let Whereabouts::At(long) = find_by_identity(identity, &old) else { panic!("it is still there") };
    assert!(long.to_str().unwrap().starts_with(r"\\?\"));
    assert_eq!(fs::canonicalize(found).unwrap(), fs::canonicalize(&new).unwrap());
    fs::remove_file(&new).unwrap();
    assert_eq!(find_by_identity(identity, &old), Whereabouts::Unknown);
    let elsewhere = Identity { volume: identity.volume ^ 1, ..identity };
    assert_eq!(find_by_identity(elsewhere, &old), Whereabouts::Unknown);
}

#[test]
fn hard_links_have_one_number_and_folders_say_what_they_are() {
    let folder = TestFolder::new();
    let (one, two) = (folder.0.join("one"), folder.0.join("two"));
    fs::write(&one, "x").unwrap();
    fs::hard_link(&one, &two).unwrap();
    let (one, two) = (identify(&one).unwrap(), identify(&two).unwrap());
    assert_eq!((one, one.names), (two, 2));
    assert_eq!(identify(&folder.0).unwrap().kind, ItemKind::Folder);
    assert_eq!(identify(&folder.0.join("nothing")), Err(FolderError::NotFound));
}
