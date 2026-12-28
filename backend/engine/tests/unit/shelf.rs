use super::*;
use std::{fs::File, io::Write, os::windows::fs::OpenOptionsExt};

struct TestFolder(crate::free_folder::FreeFolder);

impl TestFolder {
    fn new(name: &str) -> Self {
        let folder = crate::free_folder::free_folder(name);
        Self(folder)
    }
}

fn place(kind: MyFolder) -> Option<PathBuf> {
    (kind != MyFolder::Music).then(|| PathBuf::from(format!("C:\\{kind:?}")))
}

fn named(folder: &TestFolder) -> Vec<(String, bool, Option<PathBuf>)> {
    let downloads = read(&folder.0, SystemTime::now(), &place).unwrap();
    let mut named: Vec<_> = downloads.into_iter().map(|it| (it.name, it.is_running, it.to)).collect();
    named.sort();
    named
}

#[test]
fn finished_files_have_a_place_to_go_and_say_where_they_came_from() {
    let folder = TestFolder::new("finished");
    for name in ["photo.JPG", "song.mp3", "tool.exe", "paper.pdf"] {
        fs::write(folder.0.join(name), "x").unwrap();
    }
    fs::create_dir(folder.0.join("folder")).unwrap();
    fs::write(folder.0.join("paper.pdf:Zone.Identifier"), "ReferrerUrl=https://site.test/x").unwrap();
    let to = |name: &str| Some(PathBuf::from(format!("C:\\{name}")));
    let expected =
        [("paper.pdf", to("Documents")), ("photo.JPG", to("Pictures")), ("song.mp3", None), ("tool.exe", None)];
    assert_eq!(named(&folder), expected.map(|(name, to)| (name.to_owned(), false, to)));
    let all = read(&folder.0, SystemTime::now(), &place).unwrap();
    let paper = all.iter().find(|it| it.name == "paper.pdf").unwrap();
    assert_eq!(paper.site.as_deref(), Some("site.test"));
    // A week later nothing of this is new.
    assert!(read(&folder.0, SystemTime::now() + NEW + Duration::from_secs(60), &place).unwrap().is_empty());
}

#[test]
fn a_running_download_is_never_offered_to_be_moved() {
    let folder = TestFolder::new("running");
    fs::write(folder.0.join("movie.mp4.crdownload"), "x").unwrap();
    // Firefox: an empty file with the final name, and the real one beside it.
    fs::write(folder.0.join("book.pdf"), "").unwrap();
    fs::write(folder.0.join("book.pdf.part"), "x").unwrap();
    let mut open = File::create(folder.0.join("plain.png")).unwrap();
    open.write_all(b"half").unwrap();
    let running = |name: &str| (name.to_owned(), true, None);
    assert_eq!(named(&folder), [running("book.pdf"), running("movie.mp4"), running("plain.png")]);
    drop(open);
    assert_eq!(named(&folder)[2], ("plain.png".to_owned(), false, Some("C:\\Pictures".into())));
}

#[test]
fn a_file_that_is_only_online_is_not_opened() {
    let folder = TestFolder::new("online");
    let path = folder.0.join("paper.pdf");
    // Windows' old mark for it, which some cloud drives still use.
    let open = File::options().write(true).create_new(true).attributes(0x1000).open(&path).unwrap();
    fs::write(folder.0.join("paper.pdf:Zone.Identifier"), "ReferrerUrl=https://site.test/x").unwrap();
    let all = read(&folder.0, SystemTime::now(), &place).unwrap();
    // Opening it would show the other program and the mark.
    assert!(!all[0].is_running && all[0].site.is_none());
    drop(open);
}

#[test]
fn a_missing_folder_is_an_error_and_files_that_are_at_home_stay() {
    let folder = TestFolder::new("home");
    assert!(read(&folder.0.join("gone"), SystemTime::now(), &place).is_err());
    fs::write(folder.0.join("a.pdf"), "x").unwrap();
    let same = |_| Some(folder.0.clone());
    assert_eq!(read(&folder.0, SystemTime::now(), &same).unwrap()[0].to, None);
}
