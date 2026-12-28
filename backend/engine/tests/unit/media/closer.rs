use std::fs::File;

use super::*;
use crate::Engine;

struct Folder(PathBuf, Media);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("closer-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let media = Engine::new(&folder.join("data")).media;
        Self(folder, media)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn bytes_come_from_any_place_of_a_very_large_file() {
    let folder = Folder::new("bytes");
    let path = folder.0.join("large.bin");
    let read = |at, count| folder.1.bytes(path.clone(), at, count).unwrap().next_blocking().unwrap();
    fs::write(&path, b"0123456789").unwrap();
    assert_eq!(read(4, 3), Ok(Bytes { at: 4, bytes: b"456".into(), size: 10 }));
    assert_eq!(read(8, 100).unwrap().bytes, b"89");
    assert_eq!(read(50, 5).unwrap().bytes, b"");
    fs::remove_file(&path).unwrap();
    assert_eq!(read(0, 5), Err("not_found"));
    // It takes no room on the disk, because nothing is written into it.
    File::create(&path).unwrap();
    let made = std::process::Command::new("fsutil").args(["sparse", "setflag"]).arg(&path).output();
    if made.is_ok_and(|made| made.status.success()) {
        let size = 50 << 30;
        File::options().write(true).open(&path).unwrap().set_len(size).unwrap();
        let end = read(size - 4, 100).unwrap();
        assert_eq!((end.bytes, end.size), (vec![0; 4], size));
    }
}

#[test]
fn a_folder_shows_its_newest_files_from_every_level() {
    let folder = Folder::new("folder");
    let deep = folder.0.join("shown").join("deep");
    fs::create_dir_all(&deep).unwrap();
    let day = |days: u64| SystemTime::UNIX_EPOCH + Duration::from_secs(days * 86_400);
    for number in 0..12_u64 {
        let place = if number % 2 == 0 { &deep } else { deep.parent().unwrap() };
        let path = place.join(format!("{number}.txt"));
        fs::write(&path, "1234").unwrap();
        File::options().write(true).open(&path).unwrap().set_modified(day(20_000 + number)).unwrap();
    }
    let work = folder.1.inside(folder.0.join("shown")).unwrap();
    let last = std::iter::from_fn(|| work.next_blocking()).last().unwrap();
    assert!(last.is_done);
    assert_eq!((last.sum.files, last.sum.folders, last.sum.size), (12, 1, 48));
    let names: Vec<_> = last.newest.iter().map(|file| file.path.file_name().unwrap().to_str().unwrap()).collect();
    assert_eq!(names, ["11.txt", "10.txt", "9.txt", "8.txt", "7.txt", "6.txt", "5.txt", "4.txt"]);
    assert_eq!((last.newest[1].modified, last.newest[1].size), (day(20_010), 4));
    assert!(last.newest[1].path.exists());
}

#[test]
fn a_sheet_has_dates_also_when_windows_knows_nothing_more() {
    let folder = Folder::new("sheet");
    let path = folder.0.join("plain.zzz");
    fs::write(&path, "12345").unwrap();
    let sheet = folder.1.sheet(path, vec!["System.Title"]).unwrap().next_blocking().unwrap().unwrap();
    assert_eq!((sheet.size, sheet.details), (5, vec![String::new()]));
    assert!(sheet.modified.is_some() && sheet.created.is_some());
}
