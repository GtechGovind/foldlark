use super::*;
use crate::free_folder::free_folder;

#[test]
fn a_file_is_replaced_whole_and_nothing_stays_beside_it() {
    let folder = free_folder("replace-file");
    let file = folder.join("list.json");
    replace_file(&file, b"a long first text").unwrap();
    replace_file(&file, b"second").unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"second");
    // A folder has the name, so it fails, and the half made file goes again.
    let taken = folder.join("taken");
    fs::create_dir_all(taken.join("full")).unwrap();
    assert!(replace_file(&taken, b"text").is_err());
    assert!(taken.join("full").is_dir());
    let mut names: Vec<_> = fs::read_dir(&*folder).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    names.sort();
    assert_eq!(names, ["list.json", "taken"]);
}
