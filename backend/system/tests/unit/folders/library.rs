use std::fs;

use super::{super::test_folder::TestFolder, *};

const EMPTY: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<libraryDescription xmlns="http://schemas.microsoft.com/windows/2009/library"><version>1</version>
<isLibraryPinned>false</isLibraryPinned><searchConnectorDescriptionList/></libraryDescription>"#;

#[test]
fn a_library_gets_other_folders() {
    let folder = TestFolder::new();
    let library = folder.0.join("Test.library-ms");
    fs::write(&library, EMPTY).unwrap();
    let plain = |name: &str| {
        fs::create_dir(folder.0.join(name)).unwrap();
        folder.0.join(name).to_str().unwrap().trim_start_matches(r"\\?\").to_owned()
    };
    let (one, two) = (plain("one"), plain("two"));
    assert_eq!(library_folders(&library).unwrap(), None);
    set_library_folders(&library, Some(&format!("{one}\n{two}\n"))).unwrap();
    assert_eq!(library_folders(&library).unwrap(), Some(format!("{one}\n{two}")));
    set_library_folders(&library, Some(&two)).unwrap();
    assert_eq!(library_folders(&library).unwrap(), Some(two.clone()));
    let before = fs::read(&library).unwrap();
    assert!(set_library_folders(&library, Some(&format!("{two}-gone"))).is_err());
    assert_eq!(set_library_folders(&library, None), Err(OperationError::NotKept));
    assert_eq!(fs::read(&library).unwrap(), before);
}
