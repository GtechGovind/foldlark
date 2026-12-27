use super::{super::test_folder::TestFolder, *};

#[test]
fn a_folder_gets_an_icon_and_loses_it_again() {
    let folder = TestFolder::new();
    assert_eq!(folder_icon(&folder.0).unwrap(), None);
    let look = r"C:\Windows\System32\shell32.dll,-4";
    set_folder_icon(&folder.0, Some(look)).unwrap();
    assert_eq!(folder_icon(&folder.0).unwrap().as_deref(), Some(look));
    set_folder_icon(&folder.0, None).unwrap();
    assert_eq!(folder_icon(&folder.0).unwrap(), None);
    assert_eq!(set_folder_icon(&folder.0, Some("a\n[x]")), Err(OperationError::NotKept));
}
