use std::process::Command;

use super::*;
use crate::folders::test_folder::TestFolder;

#[test]
fn a_junction_says_where_it_leads_and_other_items_do_not() {
    let test = TestFolder::new();
    let (target, link) = (test.0.join("target"), test.0.join("link"));
    fs::create_dir(&target).unwrap();
    // Symbolic links need a right that not everyone has. Junctions do not.
    let made = Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(&target).output().unwrap();
    assert!(made.status.success());
    let found = link_target(&link).unwrap();
    assert_eq!(fs::canonicalize(found).unwrap(), fs::canonicalize(&target).unwrap());
    assert_eq!(link_target(&target), None);
    // It says so also when nothing is there any more.
    fs::remove_dir(&target).unwrap();
    assert!(link_target(&link).unwrap().ends_with("target"));
    fs::remove_dir(&link).unwrap();
}

#[test]
fn a_file_that_only_looks_like_a_shortcut_leads_nowhere() {
    let test = TestFolder::new();
    let fake = test.0.join("fake.LNK");
    fs::write(&fake, "not a shortcut").unwrap();
    assert_eq!(link_target(&fake), None);
    assert_eq!(link_target(&test.0.join("missing.lnk")), None);
}

#[test]
fn a_target_is_written_as_people_write_it() {
    assert_eq!(plain(Path::new(r"\\?\C:\one\..\two")), Path::new(r"C:\two"));
    assert_eq!(plain(Path::new(r"C:\links\..\files")), Path::new(r"C:\files"));
    assert_eq!(plain(Path::new(r"\\server\share\one")), Path::new(r"\\server\share\one"));
}
