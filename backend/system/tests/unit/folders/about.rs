use std::os::windows::{fs::symlink_file, process::CommandExt};

use super::{super::test_folder::TestFolder, *};

#[test]
fn attributes_go_on_and_off_one_by_one() {
    let folder = TestFolder::new();
    let file = folder.file("a.");
    set_attribute(&file, FILE_ATTRIBUTE_HIDDEN, true).unwrap();
    set_attribute(&file, FILE_ATTRIBUTE_READONLY, true).unwrap();
    let now = about(&file).unwrap();
    assert!(now.is_hidden && now.is_read_only && !now.is_folder);
    assert_eq!((now.size, now.names), (4, 1));
    set_attribute(&file, FILE_ATTRIBUTE_READONLY, false).unwrap();
    set_attribute(&file, FILE_ATTRIBUTE_HIDDEN, false).unwrap();
    let now = about(&file).unwrap();
    assert!(!now.is_hidden && !now.is_read_only);
}

#[test]
fn compression_makes_a_file_smaller_and_keeps_it() {
    let folder = TestFolder::new();
    let file = folder.file("big.txt");
    let text = "the same again. ".repeat(50_000);
    fs::write(&file, &text).unwrap();
    let before = about(&file).unwrap();
    match set_compressed(&file, true) {
        // This drive cannot do it.
        Err(OperationError::NotSupported) => return,
        done => done.unwrap(),
    }
    let after = about(&file).unwrap();
    assert!(after.is_compressed && after.on_disk < before.on_disk / 2);
    assert_eq!((after.size, after.changed), (before.size, before.changed));
    assert_eq!(fs::read_to_string(&file).unwrap(), text);
    set_compressed(&folder.0, true).unwrap();
    assert!(about(&folder.file("new")).unwrap().is_compressed);
    set_compressed(&file, false).unwrap();
    assert!(!about(&file).unwrap().is_compressed);
}

#[test]
fn encryption_works_or_says_that_it_cannot() {
    let folder = TestFolder::new();
    let file = folder.file("secret.txt");
    match set_encrypted(&file, true) {
        Ok(()) => {
            assert!(about(&file).unwrap().is_encrypted);
            set_encrypted(&file, false).unwrap();
        }
        Err(error) => assert_eq!(error, OperationError::NotSupported),
    }
    assert!(!about(&file).unwrap().is_encrypted);
    assert_eq!(fs::read_to_string(&file).unwrap(), "test");
}

#[test]
fn links_say_where_they_lead() {
    let folder = TestFolder::new();
    let file = folder.file("a.txt");
    fs::hard_link(&file, folder.0.join("b.txt")).unwrap();
    assert_eq!(about(&file).unwrap().names, 2);
    // Only with developer mode or as an administrator.
    if symlink_file(&file, folder.0.join("link")).is_ok() {
        let link = about(&folder.0.join("link")).unwrap().link.unwrap();
        assert_eq!(link.0, LinkKind::Symbolic);
    }
    let inner = folder.0.join("inner");
    fs::create_dir(&inner).unwrap();
    let plain = |path: &Path| path.to_str().unwrap().trim_start_matches(r"\\?\").to_owned();
    let made = std::process::Command::new("cmd")
        .raw_arg(format!(r#"/c mklink /J "{}" "{}""#, plain(&folder.0.join("way")), plain(&inner)))
        .output()
        .unwrap();
    assert!(made.status.success());
    let way = about(&folder.0.join("way")).unwrap();
    assert_eq!(way.link.unwrap().0, LinkKind::Junction);
    assert!(about(&inner).unwrap().link.is_none());
    fs::remove_dir(folder.0.join("way")).unwrap();
}
