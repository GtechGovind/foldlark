use super::*;
use crate::test_files::Temp;

fn target(folder: &Temp, names: &[&str]) -> Target {
    Target { folder: folder.0.clone(), items: names.iter().map(|name| folder.0.join(name)).collect(), is_drop: false }
}

#[test]
fn the_most_special_kind_comes_first() {
    let folder = Temp::new();
    folder.file("a.TXT");
    let kinds = kinds(&target(&folder, &["a.TXT"]));
    let at = |kind: &str| kinds.iter().position(|other| other == kind).unwrap_or_else(|| panic!("no {kind}"));
    assert!(at(".txt") < at(r"SystemFileAssociations\.txt"));
    assert!(at(r"SystemFileAssociations\.txt") < at("*"));
    assert_eq!(kinds.last().unwrap(), "AllFilesystemObjects");
}

#[test]
fn a_selection_has_what_all_of_it_shares() {
    let folder = Temp::new();
    for name in ["a.txt", "b.txt", "c.png", "no ending"] {
        folder.file(name);
    }
    std::fs::create_dir(folder.0.join("d")).unwrap();
    assert_eq!(kinds(&target(&folder, &["a.txt", "b.txt"])), kinds(&target(&folder, &["a.txt"])));
    assert_eq!(kinds(&target(&folder, &["a.txt", "c.png"])), ["*", "AllFilesystemObjects"]);
    assert_eq!(kinds(&target(&folder, &["no ending"])), ["*", "AllFilesystemObjects"]);
    assert_eq!(kinds(&target(&folder, &["a.txt", "d"])), ["AllFilesystemObjects"]);
    assert_eq!(kinds(&target(&folder, &["d"])), ["Directory", "Folder", "AllFilesystemObjects"]);
    assert_eq!(kinds(&target(&folder, &[])), [r"Directory\Background"]);
}

#[test]
fn a_drive_is_no_plain_folder() {
    let drive = Target { folder: r"C:\".into(), items: vec![r"C:\".into()], is_drop: false };
    assert_eq!(kinds(&drive), ["Drive", "Folder"]);
}

#[test]
fn a_drop_is_about_the_folder_it_goes_to() {
    let target = |folder: &str| Target { folder: folder.into(), items: vec![r"C:\a\b.txt".into()], is_drop: true };
    assert_eq!(kinds(&target(r"C:\a")), ["Directory", "Folder"]);
    assert_eq!(kinds(&target(r"C:\")), ["Drive", "Folder"]);
}
