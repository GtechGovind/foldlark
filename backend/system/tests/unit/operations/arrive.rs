use std::time::{Duration, UNIX_EPOCH};

use super::*;

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("foldlark-arrive-{}-{name}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> =
        fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

#[test]
fn a_file_has_its_name_only_when_it_is_complete() {
    let folder = folder("whole");
    let mut file = Arriving::new(&folder).unwrap();
    file.write(b"one ").unwrap();
    assert!(names(&folder).iter().all(|name| Arriving::is_part(name)));
    file.write(b"two").unwrap();
    let modified = UNIX_EPOCH + Duration::from_secs(1_600_000_000);
    file.finish(&folder.join("a.jpg"), Some(modified)).unwrap();
    drop(file);
    assert_eq!(names(&folder), ["a.jpg"]);
    assert_eq!(fs::read(folder.join("a.jpg")).unwrap(), b"one two");
    assert_eq!(fs::metadata(folder.join("a.jpg")).unwrap().modified().unwrap(), modified);
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn it_never_replaces_and_leaves_nothing_behind() {
    let folder = folder("taken");
    fs::write(folder.join("a.jpg"), "old").unwrap();
    let mut file = Arriving::new(&folder).unwrap();
    file.write(b"new").unwrap();
    assert_eq!(file.finish(&folder.join("a.jpg"), None), Err(OperationError::AlreadyExists));
    file.finish(&folder.join("a (2).jpg"), None).unwrap();
    drop(Arriving::new(&folder).unwrap());
    assert_eq!(names(&folder), ["a (2).jpg", "a.jpg"]);
    assert_eq!(fs::read(folder.join("a.jpg")).unwrap(), b"old");
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn only_our_own_names_count_as_cut_off() {
    assert!(Arriving::is_part("~foldlark-123.part"));
    for name in ["~foldlark-.part", "~foldlark-a.part", "a.part", "~foldlark-1.part.jpg", "~1-2.tmp"] {
        assert!(!Arriving::is_part(name), "{name}");
    }
}
