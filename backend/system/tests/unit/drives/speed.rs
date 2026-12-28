use super::*;

#[test]
fn paths_on_one_drive_have_one_name_also_when_they_are_not_there_yet() {
    let temp = std::env::temp_dir();
    let drive = work_drive(&temp).unwrap();
    assert_eq!(work_drive(&temp.join("not there/deep.txt")), Some(drive.clone()));
    assert_eq!(work_drive(&long_path(&temp).unwrap()), Some(drive.clone()));
    assert!(drive.root.to_string_lossy().ends_with(r":\"), "{drive:?}");
    assert_ne!(drive.speed, Speed::Far);
}

#[test]
fn a_path_that_is_none_has_no_drive() {
    assert_eq!(work_drive(Path::new("a.txt")), None);
}
