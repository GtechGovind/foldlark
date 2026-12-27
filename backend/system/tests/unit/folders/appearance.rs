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

#[test]
fn only_icons_that_someone_chose_are_shown() {
    let folder = TestFolder::new();
    assert_eq!(own_icon(&folder.0), None);
    set_folder_icon(&folder.0, Some(r"%SystemRoot%\System32\shell32.dll,-4")).unwrap();
    let (file, number) = own_icon(&folder.0).unwrap();
    assert!(file.is_file() && number == -4, "{file:?}");
    // Asking another PC for an icon would tell it who the user is.
    set_folder_icon(&folder.0, Some(r"\\server\share\a.ico,0")).unwrap();
    assert_eq!(own_icon(&folder.0), None);
    let named = folder.0.join("named");
    std::fs::create_dir(&named).unwrap();
    set_folder_icon(&named, Some(r"C:\Windows\System32\shell32.dll,-4")).unwrap();
    assert!(own_icon(&named).is_some());
    // As Windows does it for Documents.
    let list = named.join("desktop.ini");
    let mut text = std::fs::read_to_string(&list).unwrap();
    text.push_str("\r\nLocalizedResourceName=@x.dll,-1\r\n");
    std::fs::remove_file(&list).unwrap();
    std::fs::write(&list, text).unwrap();
    assert_eq!(own_icon(&named), None);
}
