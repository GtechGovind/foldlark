use std::fs;

use super::*;
use crate::folders::test_folder::TestFolder;

#[test]
fn a_name_changes_but_nothing_is_ever_replaced() {
    let test = TestFolder::new();
    let (one, two) = (test.0.join("one"), test.0.join("two"));
    fs::write(&one, "1").unwrap();
    fs::write(&two, "2").unwrap();
    assert_eq!(rename_quickly(&one, &two), Err(OperationError::AlreadyExists));
    assert_eq!((fs::read_to_string(&one).unwrap(), fs::read_to_string(&two).unwrap()), ("1".into(), "2".into()));

    rename_quickly(&one, &test.0.join("ONE")).unwrap();
    let names: Vec<_> = fs::read_dir(&test.0).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    assert!(names.contains(&"ONE".into()), "{names:?}");
    assert_eq!(rename_quickly(&test.0.join("three"), &two), Err(OperationError::NotFound));
}

#[test]
fn a_file_that_is_open_elsewhere_stays() {
    use std::os::windows::fs::OpenOptionsExt;
    let test = TestFolder::new();
    let file = test.file("open");
    let held = fs::OpenOptions::new().read(true).share_mode(0).open(&file).unwrap();
    assert_eq!(rename_quickly(&file, &test.0.join("new")), Err(OperationError::InUse));
    drop(held);
    assert_eq!(rename_quickly(&file, &test.0.join("new")), Ok(()));
}
