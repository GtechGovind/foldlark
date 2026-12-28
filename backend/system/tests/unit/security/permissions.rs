use windows::Win32::Security::{
    Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1},
    SetFileSecurityW,
};

use super::*;
use crate::folders::test_folder::TestFolder;

/// Gives a file in the test's own folder other rights, in the short words of Windows.
fn set_rights(file: &Path, rights: &str) {
    let mut block = Block(PSECURITY_DESCRIPTOR::default());
    unsafe {
        let rights = HSTRING::from(rights);
        ConvertStringSecurityDescriptorToSecurityDescriptorW(&rights, SDDL_REVISION_1, &mut block.0, None).unwrap();
        SetFileSecurityW(&HSTRING::from(file), DACL_SECURITY_INFORMATION, block.0).unwrap();
    }
}

#[test]
fn an_own_file_can_be_changed_by_its_user() {
    let folder = TestFolder::new();
    let read = access(&folder.file("a.txt")).unwrap();
    assert!(read.mine >= Level::Change, "{read:?}");
    assert!(read.owner.is_some_and(|owner| !owner.is_empty()));
    assert!(!read.is_open_to_all);
    assert!(read.rights.iter().any(|right| right.is_user && right.can == Level::Everything));
}

#[test]
fn limits_are_told_in_one_line_for_each_account() {
    let folder = TestFolder::new();
    let file = folder.file("a.txt");
    // Guests may not, everyone may read, and an account that is gone may write.
    set_rights(&file, "D:P(D;;FA;;;BG)(A;;FR;;;WD)(A;;FW;;;S-1-5-21-1-2-3-4444)");
    let read = access(&file).unwrap();
    assert_eq!(read.mine, Level::Read);
    assert_eq!(read.rights.len(), 3, "{read:?}");
    let by = |can, cannot| read.rights.iter().find(|right| (right.can, right.cannot) == (can, cannot));
    assert!(by(Level::Read, Level::Nothing).is_some_and(|right| !right.is_unknown));
    assert!(by(Level::Nothing, Level::Everything).is_some());
    let gone = by(Level::Write, Level::Nothing).unwrap();
    assert!(gone.is_unknown && gone.name == "S-1-5-21-1-2-3-4444");
}

#[test]
fn a_file_of_windows_is_not_ours() {
    let read = access(Path::new(r"C:\Windows\System32\kernel32.dll")).unwrap();
    assert_eq!(read.mine, Level::Read);
    assert!(read.rights.len() > 1);
    assert_eq!(access(Path::new(r"C:\no such file here")), Err(OperationError::NotFound));
}
