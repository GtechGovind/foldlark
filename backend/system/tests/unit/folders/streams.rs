use std::fs;

use super::{super::test_folder::TestFolder, *};

#[test]
fn hidden_streams_are_found_and_can_be_read() {
    let folder = TestFolder::new();
    let file = folder.file("a.txt");
    assert_eq!(streams(&file).unwrap(), []);
    fs::write(format!("{}:note", file.display()), "hidden").unwrap();
    fs::write(format!("{}:ü more", folder.0.display()), "in a folder").unwrap();
    let found = streams(&file).unwrap();
    assert_eq!((found.len(), found[0].name.as_str(), found[0].size), (1, "note", 6));
    assert_eq!(fs::read_to_string(&found[0].path).unwrap(), "hidden");
    assert_eq!(streams(&folder.0).unwrap()[0].name, "ü more");
    assert_eq!(streams(&folder.0.join("gone")), Err(FolderError::NotFound));
}

#[test]
fn all_names_of_one_file_are_found() {
    let folder = TestFolder::new();
    let file = folder.file("one.txt");
    assert_eq!(names(&file).unwrap().len(), 1);
    fs::create_dir(folder.0.join("in")).unwrap();
    fs::hard_link(&file, folder.0.join(r"in\two.txt")).unwrap();
    let found = names(&file).unwrap();
    assert_eq!(found.len(), 2);
    assert!(found.iter().all(|name| fs::read_to_string(name).unwrap() == "test"), "{found:?}");
    assert!(found.iter().any(|name| name.ends_with(r"in\two.txt")));
}
