use super::*;
use crate::{
    drive::list::{Entry, FOLDER},
    names::ROOT,
};
use backend_system::signal::Signal;
use std::sync::{atomic::Ordering, mpsc::channel};

fn drive(root: &str, files: &[(&str, u64, u32)]) -> Arc<Drive> {
    let mut names = Names::new();
    let entry = |name: &str, size, modified, flags| Entry { name: name.into(), size, modified, flags, file: 0 };
    let folder = names.add(ROOT, &entry("Folder.big", 0, 99, FOLDER)).unwrap();
    for (name, size, modified) in files {
        names.add(folder, &entry(name, *size, *modified, 0)).unwrap();
    }
    let gone = names.add(ROOT, &entry("gone.jpg", 1 << 40, 100, 0)).unwrap();
    names.remove(ROOT, &[gone]);
    let drive = Drive::new(root.into(), names, Signal::new().unwrap(), channel().0);
    drive.online.store(true, Ordering::Release);
    Arc::new(drive)
}

#[test]
fn kinds_largest_and_newest_over_all_drives() {
    let drives = [
        drive("R:\\", &[("a.JPG", 5, 1), ("b.jpg", 7, 9), (".gitignore", 1, 3), ("no ending", 2, 4)]),
        drive("S:\\", &[("film.mkv", 5_000_000_000, 2), ("a. sentence that goes on", 3, 5)]),
        drive("T:\\", &[("hidden.mkv", 9, 9)]),
    ];
    drives[2].online.store(false, Ordering::Release);
    let run = |view, limit| explore(&drives, view, limit, &|| false).unwrap();

    let share = |ending: &str, files, bytes| KindShare { ending: ending.into(), files, bytes };
    let kinds = [share("mkv", 1, 5_000_000_000), share("jpg", 2, 12), share("", 3, 6)];
    assert_eq!(run(Explore::Kinds, 10), Explored::Kinds(kinds.to_vec()));
    assert_eq!(run(Explore::Kinds, 1), Explored::Kinds(kinds[..1].to_vec()));

    let paths = |view| match run(view, 2) {
        Explored::Files(files) => files.iter().map(|file| file.path.display().to_string()).collect::<Vec<_>>(),
        Explored::Kinds(_) => panic!("files were asked for"),
    };
    assert_eq!(paths(Explore::Largest), ["S:\\Folder.big\\film.mkv", "R:\\Folder.big\\b.jpg"]);
    assert_eq!(paths(Explore::Newest), ["R:\\Folder.big\\b.jpg", "S:\\Folder.big\\a. sentence that goes on"]);
    assert_eq!(explore(&drives, Explore::Largest, 2, &|| true), None);
}
