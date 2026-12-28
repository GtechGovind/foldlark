use std::{ffi::OsString, fs, os::windows::fs::symlink_file, process::Command};

use super::*;
use crate::folders::test_folder::TestFolder;

fn open(path: &Path, what_for: For) -> Held {
    Held::open(path, what_for).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// Every user may make this kind of link to a folder.
fn junction(link: &Path, to: &Path) {
    let made = Command::new("cmd").arg("/c").arg("mklink").arg("/J").arg(link).arg(to).output().unwrap();
    assert!(made.status.success());
}

#[test]
fn a_link_on_the_way_is_refused_and_a_link_itself_is_not_followed() {
    let test = TestFolder::new();
    let (real, link) = (test.0.join("real"), test.0.join("link"));
    fs::create_dir_all(real.join("in")).unwrap();
    fs::write(real.join("in\\file"), "text").unwrap();
    junction(&link, &real);
    assert!(Held::open(&real.join("in\\file"), For::Reading).is_ok());
    let error = Held::open(&link.join("in\\file"), For::Reading).err().unwrap();
    assert!(is_link_error(&error), "{error}");
    let held = open(&link, For::Removing);
    assert!(held.facts().unwrap().is_link());
    held.delete().unwrap();
    drop(held);
    assert!(!link.exists() && real.join("in\\file").exists());
}

#[test]
fn a_held_item_and_the_folders_above_it_keep_their_names() {
    let test = TestFolder::new();
    let top = test.0.join("top");
    fs::create_dir_all(top.join("in")).unwrap();
    let held = open(&top.join("in"), For::Adding);
    assert!(fs::rename(top.join("in"), top.join("other")).is_err());
    assert!(fs::rename(&top, test.0.join("other")).is_err());
    assert!(fs::remove_dir(top.join("in")).is_err());
    held.make(OsStr::new("new"), ItemKind::Folder).unwrap();
    drop(held);
    fs::rename(&top, test.0.join("other")).unwrap();
    assert!(test.0.join("other\\in\\new").is_dir());
}

#[test]
fn only_one_name_leads_into_a_folder() {
    let test = TestFolder::new();
    fs::create_dir_all(test.0.join("in")).unwrap();
    fs::write(test.0.join("secret"), "text").unwrap();
    let held = open(&test.0.join("in"), For::Adding);
    for name in ["..", ".", "", "..\\secret", "a/b", "a:b", "C:\\Windows", "a\0b"] {
        assert!(held.child(OsStr::new(name), For::Reading).is_err(), "{name}");
        assert!(held.make(OsStr::new(name), ItemKind::File).is_err(), "{name}");
    }
    for path in [r"\\server\share\x", r"\\.\C:\x", "relative", r"C:\a\..\b", r"C:\a:b", "C:a"] {
        assert!(Held::open(Path::new(path), For::Looking).is_err(), "{path}");
    }
    assert!(Held::open(Path::new(r"C:\"), For::Looking).unwrap().facts().unwrap().is_folder());
}

#[test]
fn it_moves_without_replacing_and_deletes_read_only_files() {
    let test = TestFolder::new();
    let at = |name: &str| test.0.join(name);
    fs::write(at("one"), "one").unwrap();
    fs::write(at("two"), "two").unwrap();
    fs::create_dir(at("in")).unwrap();
    let (held, folder) = (open(&at("one"), For::Removing), open(&at("in"), For::Adding));
    let same = open(&test.0, For::Adding);
    assert_eq!(held.move_to(&same, OsStr::new("two")).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
    held.move_to(&folder, OsStr::new("a longer name than before.txt")).unwrap();
    assert!(held.real_path().unwrap().ends_with("in\\a longer name than before.txt"));
    let mut rights = fs::metadata(at("two")).unwrap().permissions();
    rights.set_readonly(true);
    fs::set_permissions(at("two"), rights).unwrap();
    open(&at("two"), For::Removing).delete().unwrap();
    assert!(!at("two").exists() && !at("one").exists());
    assert_eq!(fs::read_to_string(at("in\\a longer name than before.txt")).unwrap(), "one");
}

#[test]
fn a_changed_or_swapped_item_looks_different() {
    let test = TestFolder::new();
    let folder = test.0.join("folder");
    fs::create_dir_all(folder.join("deep")).unwrap();
    for number in 0..700 {
        fs::write(folder.join(format!("a file with quite a long name, number {number}")), "text").unwrap();
    }
    fs::write(folder.join("deep\\file"), "1234567").unwrap();
    let look = |path: &Path| Held::look(path, true, &|| false).unwrap();
    let before = look(&folder);
    let inside = before.inside.unwrap();
    assert_eq!((inside.items, inside.bytes, inside.links), (702, 700 * 4 + 7, 0));
    assert_eq!(look(&folder), before);
    let held = open(&folder, For::Reading);
    assert_eq!((held.list().unwrap().len(), held.list().unwrap().len()), (701, 701));
    fs::write(folder.join("deep\\file"), "12345678").unwrap();
    assert_ne!(look(&folder).inside, before.inside);
    let file = test.0.join("file");
    fs::write(&file, "text").unwrap();
    let before = look(&file);
    fs::rename(&file, test.0.join("aside")).unwrap();
    fs::copy(test.0.join("aside"), &file).unwrap();
    assert_ne!(look(&file).id, before.id);
}

#[test]
fn the_other_parts_of_a_file_are_found_and_written() {
    let test = TestFolder::new();
    let (from, to) = (test.0.join("from"), test.0.join("to"));
    fs::write(&from, "text").unwrap();
    let mut mark = OsString::from(&from);
    mark.push(":Zone.Identifier");
    fs::write(&mark, "[ZoneTransfer]").unwrap();
    let held = open(&from, For::Reading);
    // While it is copied, nobody else changes it.
    let copying = open(&from, For::Copying);
    assert!(fs::write(&from, "other").is_err());
    drop(copying);
    let parts = held.parts().unwrap();
    assert_eq!(parts.len(), 1);
    fs::write(&to, "").unwrap();
    let new = open(&to, For::Reading);
    io::copy(&mut held.part(&parts[0], false).unwrap(), &mut new.part(&parts[0], true).unwrap()).unwrap();
    let mut mark = OsString::from(&to);
    mark.push(":Zone.Identifier");
    assert_eq!(fs::read_to_string(&mark).unwrap(), "[ZoneTransfer]");
}

#[test]
fn a_link_to_a_file_counts_as_a_link() {
    let test = TestFolder::new();
    fs::write(test.0.join("real"), "text").unwrap();
    // Without developer mode only administrators may make these.
    if symlink_file(test.0.join("real"), test.0.join("link")).is_ok() {
        assert_eq!(open(&test.0, For::Reading).inside(&|| false).unwrap().links, 1);
    }
}
