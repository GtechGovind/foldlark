use std::fs;

use super::*;

/// The window itself is never shown here: it would open in front of whoever uses the PC.
#[test]
fn files_and_folders_can_be_shared_and_missing_ones_say_so() {
    let folder = std::env::temp_dir().join(format!("sheet-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join("ünï.txt");
    fs::write(&file, "x").unwrap();
    let files = Shareable::new(&[file, folder.clone()], "2 items".into()).unwrap();
    let names: Vec<_> = files.items.iter().map(|item| item.resolve().unwrap().Name().unwrap().to_string()).collect();
    assert_eq!(names, ["ünï.txt", folder.file_name().unwrap().to_str().unwrap()]);
    assert_eq!(Shareable::new(&[folder.join("gone")], String::new()).err(), Some(ShellError::NotFound));
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn without_a_window_nothing_is_shown() {
    assert_eq!(show_sheet(Shareable { items: Vec::new(), title: String::new() }), Err(ShellError::Failed));
}
