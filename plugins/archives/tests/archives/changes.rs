//! Changing an archive, and what files keep on their way through one.

use std::{
    fs,
    path::Path,
    time::{Duration, UNIX_EPOCH},
};

use plugin_api::archives::{Added, Changes, Format, How, Level, Password, Question, Source};

use crate::build::{Folder, Told, all, ask, list, pack, tar, unpack, zip};

const MARK: &str = "[ZoneTransfer]\r\nZoneId=3\r\n";

fn change(archive: &Path, to: &Path, changes: Changes, password: Option<Password>) -> Told {
    ask(Question::Change { archive: archive.into(), to: to.into(), changes, password })
}

fn how(format: Format, password: Option<Password>) -> How {
    How { format, level: Level::Normal, password, part_size: None }
}

#[test]
fn adds_removes_and_renames() {
    let folder = Folder::new();
    let from = folder.empty("in");
    for (name, content) in [("a/1.txt", "1"), ("a/2.txt", "2"), ("only/x.txt", "x"), ("old/deep/3.txt", "3")] {
        folder.file(&format!("in/{name}"), content);
    }
    let new = folder.file("new.txt", "new");
    for format in [Format::Zip, Format::SevenZip, Format::TarZst] {
        let archive = folder.0.join(format!("a{}", format.ending()));
        let items: Vec<_> = ["a", "only", "old"].map(|name| (from.join(name), name)).into();
        let items: Vec<_> = items.iter().map(|(path, name)| (path.as_path(), *name)).collect();
        pack(&items, &archive, how(format, None)).answer.unwrap();
        let before = fs::read(&archive).unwrap();
        let changes = Changes {
            remove: vec!["a/1.txt".into(), "only/x.txt".into()],
            rename: vec![("old".into(), "young".into())],
            add: vec![
                Added { from: Source::Disk(new.clone()), to: "a/new.txt".into() },
                Added { from: Source::EmptyFolder, to: "folder".into() },
            ],
        };
        let changed = folder.0.join(format!("changed{}", format.ending()));
        assert_eq!(change(&archive, &changed, changes, None).answer.unwrap().files, 3);
        assert_eq!(fs::read(&archive).unwrap(), before);
        let to = folder.empty(&format!("out{}", format.ending()));
        unpack(&changed, &to).answer.unwrap();
        let expected = ["a/", "a/2.txt", "a/new.txt", "folder/", "only/", "young/", "young/deep/", "young/deep/3.txt"];
        assert_eq!(all(&to).into_keys().collect::<Vec<_>>(), expected);
    }
}

#[test]
fn a_folder_stays_when_its_last_file_goes() {
    let folder = Folder::new();
    let archive = folder.file("a.zip", zip(&[(b"dir/sub/one.txt", "1", None), (b"two.txt", "2", None)]));
    let changed = folder.0.join("b.zip");
    let changes = Changes { remove: vec!["dir/sub/one.txt".into()], ..Changes::default() };
    change(&archive, &changed, changes, None).answer.unwrap();
    let names: Vec<_> = list(&changed).entries.into_iter().map(|entry| entry.name).collect();
    assert_eq!(names, ["two.txt", "dir/sub"]);
}

#[test]
fn a_locked_archive_stays_locked() {
    let folder = Folder::new();
    let from = folder.file("one.txt", "one");
    let archive = folder.0.join("a.zip");
    let password = Some(Password("key".into()));
    pack(&[(&from, "one.txt")], &archive, how(Format::Zip, password.clone())).answer.unwrap();
    let changes =
        Changes { add: vec![Added { from: Source::Disk(from.clone()), to: "two.txt".into() }], ..Changes::default() };
    let changed = folder.0.join("b.zip");
    assert_eq!(change(&archive, &changed, changes.clone(), None).answer, Err("archive_password"));
    assert!(!changed.exists());
    change(&archive, &changed, changes, password).answer.unwrap();
    assert!(list(&changed).entries.iter().all(|entry| entry.locked));
}

#[test]
fn what_can_only_be_read_is_not_changed() {
    let folder = Folder::new();
    let archive = folder.file("a.tar", tar(&[(b'0', "a", "a"), (b'1', "b", "a")]));
    // The other one would then point to nothing.
    let changes = Changes { remove: vec!["a".into()], ..Changes::default() };
    assert_eq!(change(&archive, &folder.0.join("b.tar"), changes, None).answer, Err("archive_read_only"));
    assert!(!folder.0.join("b.tar").exists());
}

#[test]
fn files_keep_their_date_and_the_mark_of_the_archive() {
    let folder = Folder::new();
    let from = folder.file("in/one.txt", "one");
    let date = UNIX_EPOCH + Duration::from_secs(1_500_000_000);
    fs::File::options().write(true).open(&from).unwrap().set_modified(date).unwrap();
    let archive = folder.0.join("a.zip");
    pack(&[(&folder.0.join("in"), "in")], &archive, how(Format::Zip, None)).answer.unwrap();
    let to = folder.empty("unmarked");
    unpack(&archive, &to).answer.unwrap();
    assert!(fs::read(to.join("in/one.txt:Zone.Identifier")).is_err());

    fs::write(folder.0.join("a.zip:Zone.Identifier"), MARK).unwrap();
    let to = folder.empty("marked");
    unpack(&archive, &to).answer.unwrap();
    assert_eq!(fs::read_to_string(to.join("in/one.txt:Zone.Identifier")).unwrap(), MARK);
    assert_eq!(fs::metadata(to.join("in/one.txt")).unwrap().modified().unwrap(), date);

    let changed = folder.0.join("b.zip");
    let changes = Changes { rename: vec![("in".into(), "out".into())], ..Changes::default() };
    change(&archive, &changed, changes, None).answer.unwrap();
    assert_eq!(fs::read_to_string(folder.0.join("b.zip:Zone.Identifier")).unwrap(), MARK);
}

#[test]
fn nothing_is_written_over() {
    let folder = Folder::new();
    let from = folder.file("one.txt", "one");
    let there = folder.file("a.zip", "mine");
    assert_eq!(pack(&[(&from, "one.txt")], &there, how(Format::Zip, None)).answer, Err("already_exists"));
    assert_eq!(fs::read_to_string(there).unwrap(), "mine");
}
