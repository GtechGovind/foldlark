use std::os::windows::fs::OpenOptionsExt;

use super::*;

struct TestFolder(crate::free_folder::FreeFolder);

impl TestFolder {
    fn new(name: &str) -> Self {
        Self(crate::free_folder::free_folder(name))
    }

    fn file(&self, name: &str, size: usize) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![0; size]).unwrap();
    }

    fn places(&self) -> Where {
        let folder = |name| Some(self.0.join(name));
        Where { temporary: folder("temp"), local: folder("local"), downloads: folder("downloads") }
    }
}

fn names(found: &[Leftover]) -> Vec<(String, u64)> {
    let name = |path: &Path| path.file_name().unwrap().to_string_lossy().into_owned();
    found.iter().map(|leftover| (name(&leftover.path), leftover.bytes)).collect()
}

#[test]
fn only_what_nobody_touched_for_long_is_a_leftover() {
    let folder = TestFolder::new("old");
    for (name, size) in [("temp/small.tmp", 3), ("temp/setup/data/a", 50), ("downloads/film.mkv", 9)] {
        folder.file(name, size);
    }
    folder.file("downloads/desktop.ini", 4);
    let at = |kind, days: u32| find(kind, &folder.places(), SystemTime::now() + DAY * days, &|| false);
    assert!(at(Kind::Temporary, 0).is_empty() && at(Kind::Temporary, 6).is_empty());
    assert_eq!(names(&at(Kind::Temporary, 8)), [("setup".into(), 50), ("small.tmp".into(), 3)]);
    assert!(at(Kind::OldDownload, 89).is_empty());
    let film = &at(Kind::OldDownload, 91)[..];
    assert_eq!(names(film), [("film.mkv".into(), 9)]);
    assert_eq!(film[0].items, [folder.0.join("downloads").join("film.mkv")]);

    // Windows' old mark for a file that is only online, which some cloud drives still use.
    let mut online = fs::File::options();
    online.write(true).create_new(true).attributes(0x1000).open(folder.0.join("downloads/online.mkv")).unwrap();
    assert_eq!(names(&at(Kind::OldDownload, 91)), [("film.mkv".into(), 9)]);

    // One new file deep inside keeps the whole folder.
    let fresh = fs::File::options().write(true).open(folder.0.join("temp/setup/data/a")).unwrap();
    fresh.set_modified(SystemTime::now() + DAY * 5).unwrap();
    assert_eq!(names(&at(Kind::Temporary, 8)), [("small.tmp".into(), 3)]);
}

#[test]
fn a_cache_is_emptied_and_its_folder_stays() {
    let folder = TestFolder::new("cache");
    folder.file("local/npm-cache/one/a", 10);
    folder.file("local/npm-cache/b", 5);
    fs::create_dir_all(folder.0.join("local/CrashDumps")).unwrap();
    folder.file("local/Other program/precious", 99);
    let mut found = find(Kind::Cache, &folder.places(), SystemTime::now(), &|| false);
    assert_eq!(names(&found), [("npm-cache".into(), 15)]);
    found[0].items.sort();
    let cache = folder.0.join("local").join("npm-cache");
    assert_eq!(found[0].items, [cache.join("b"), cache.join("one")]);
}

#[test]
fn places_that_are_not_there_hold_nothing() {
    let nowhere = Where { temporary: None, local: Some(r"Q:\none".into()), downloads: Some(r"Q:\none".into()) };
    for kind in [Kind::Temporary, Kind::Cache, Kind::OldDownload] {
        assert!(find(kind, &nowhere, SystemTime::now() + DAY * 999, &|| false).is_empty());
    }
}
