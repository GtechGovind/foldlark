//! Taking things out of archives.

use std::fs;

use backend_core::operations::{conflicts::Answer, journal::OperationKind};
use backend_engine::operations::{Event, Layout, Question, Reply, Task, retry};
use plugin_api::archives::{Format, How, Password};

use crate::place::{Place, how};

fn extract(archive: &std::path::Path, to: std::path::PathBuf, layout: Layout) -> Task {
    Task::Extract { archives: vec![archive.into()], to, layout }
}

#[test]
fn here_in_a_folder_and_smart() {
    let place = Place::new();
    place.file("many/a/one.txt", "one");
    place.file("many/two.txt", "two");
    place.file("single/a/one.txt", "one");
    let many = place.pack("many", "many.zip", Format::Zip);
    let single = place.pack("single", "single.tar.zst", Format::TarZst);
    let cases = [
        (&many, Layout::Here, vec!["a/", "a/one.txt=one", "two.txt=two"]),
        (&many, Layout::Folder, vec!["many/", "many/a/", "many/a/one.txt=one", "many/two.txt=two"]),
        (&many, Layout::Smart, vec!["many/", "many/a/", "many/a/one.txt=one", "many/two.txt=two"]),
        (&single, Layout::Here, vec!["a/", "a/one.txt=one"]),
        (&single, Layout::Folder, vec!["single/", "single/a/", "single/a/one.txt=one"]),
        (&single, Layout::Smart, vec!["a/", "a/one.txt=one"]),
    ];
    for (at, (archive, layout, expected)) in cases.into_iter().enumerate() {
        let to = place.folder(&format!("out {at}"));
        place.done(extract(archive, to, layout));
        assert_eq!(place.tree(&format!("out {at}")), expected, "{layout:?}");
    }
}

#[test]
fn asks_about_taken_names_and_goes_back() {
    let place = Place::new();
    place.file("in/a/one.txt", "new one");
    place.file("in/two.txt", "two");
    let archive = place.pack("in", "x.zip", Format::Zip);
    place.file("out/a/one.txt", "old");
    let before = place.tree("out");
    let ran = place.run_with(extract(&archive, place.path("out"), Layout::Here), |question| {
        let Question::Conflict { conflict, .. } = question else { panic!("{question:?}") };
        assert_eq!(conflict.to, place.path("out/a/one.txt"));
        Reply::Conflict { answer: Answer::Replace, same_for_the_rest: false }
    });
    assert_eq!((ran.questions.len(), ran.summary.done), (1, 2));
    let after = place.tree("out");
    assert_eq!(after, ["a/", "a/one.txt=new one", "two.txt=two"]);

    let history = place.engine().operations.history(9).unwrap().next_blocking().unwrap().unwrap();
    assert_eq!(history.entries[0].kind, OperationKind::Extract);
    assert!(history.entries[0].example.starts_with(place.path("out")), "{:?}", history.entries[0].example);
    place.done(Task::Undo(None));
    assert_eq!(place.tree("out"), before);
    place.done(Task::Redo(None));
    assert_eq!(place.tree("out"), after);
}

#[test]
fn a_password_is_asked_once() {
    let place = Place::new();
    let secret = place.file("secret.txt", "secret");
    let archive = place.path("locked.zip");
    let locked = How { password: Some(Password("open".into())), ..how(Format::Zip) };
    place.done(Task::Pack { items: vec![secret], to: archive.clone(), how: locked });
    let to = place.folder("out");

    let refused = place.run_with(extract(&archive, to.clone(), Layout::Here), |_| Reply::No);
    assert_eq!((refused.summary.skipped, refused.summary.failed), (1, 0));
    assert_eq!(place.tree("out").len(), 0);

    let mut answers = ["wrong", "open"].into_iter();
    let ran = place.run_with(extract(&archive, to, Layout::Here), |question| {
        let first = answers.len() == 2;
        assert_eq!(*question, Question::Password { archive: archive.clone(), wrong: !first });
        Reply::Password(Password(answers.next().unwrap().into()))
    });
    assert_eq!(ran.questions.len(), 2);
    assert_eq!(place.tree("out"), ["secret.txt=secret"]);
    assert_eq!(place.done(Task::Test(vec![archive.clone()])).tested, Some(1));
    // It is not written anywhere.
    for file in ["app.db", "app.db-wal"] {
        let bytes = fs::read(place.path("data").join(file)).unwrap_or_default();
        assert!(!bytes.windows(4).any(|part| part == b"open"), "{file}");
    }
}

#[test]
fn a_bomb_needs_a_yes_and_leaves_nothing_without() {
    let place = Place::new();
    let zeros = place.path("zeros");
    fs::File::create(&zeros).unwrap().set_len(150 << 20).unwrap();
    let archive = place.path("bomb.zip");
    place.done(Task::Pack { items: vec![zeros], to: archive.clone(), how: how(Format::Zip) });
    let to = place.folder("out");
    for (reply, expected) in [(Reply::No, 0), (Reply::Yes, 1)] {
        let ran = place.run_with(extract(&archive, to.clone(), Layout::Here), |_| reply.clone());
        assert_eq!(ran.questions, [Question::LargeArchive { archive: archive.clone() }]);
        assert_eq!(fs::read_dir(&to).unwrap().count(), expected);
    }
}

#[test]
fn stopping_removes_only_what_this_job_made() {
    let place = Place::new();
    let big = place.path("big.bin");
    fs::File::create(&big).unwrap().set_len(1 << 30).unwrap();
    let archive = place.path("big.zip");
    place.done(Task::Pack { items: vec![big], to: archive.clone(), how: how(Format::Zip) });
    place.file("out/mine.txt", "mine");
    let job = place.engine().operations.start(extract(&archive, place.path("out"), Layout::Folder)).unwrap();
    let mut is_writing = false;
    while let Some(event) = job.next_blocking() {
        match event {
            Event::Ask(_) => {
                is_writing = true;
                job.reply(Reply::Yes);
            }
            Event::Progress(now) if is_writing && now.bytes_done > 0 => job.stop(),
            Event::Progress(_) => {}
            Event::Finished(summary) => assert!(summary.cancelled),
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(place.tree("out"), ["mine.txt=mine"]);
}

#[test]
fn many_archives_and_one_that_is_damaged() {
    let place = Place::new();
    place.file("one/1.txt", "1");
    place.file("two/2.txt", "2");
    let mut archives = vec![place.pack("one", "one.zip", Format::Zip), place.file("bad.zip", "this is no archive")];
    archives.push(place.pack("two", "two.7z", Format::SevenZip));
    let to = place.folder("out");
    let task = Task::Extract { archives, to: to.clone(), layout: Layout::Smart };
    let ran = place.run(task.clone());
    assert_eq!(place.tree("out"), ["1.txt=1", "2.txt=2"]);
    assert_eq!((ran.failures[0].path.clone(), ran.failures[0].code), (place.path("bad.zip"), "archive_unknown"));
    // Trying again leaves the good ones alone.
    let again = Task::Extract { archives: vec![place.path("bad.zip")], to, layout: Layout::Smart };
    assert_eq!(retry(&task, &ran.failures), Some(again));
}

#[test]
fn copies_single_items_out_and_puts_them_into_another_archive() {
    let place = Place::new();
    place.file("in/a/deep/one.txt", "one");
    place.file("in/a/two.txt", "two");
    place.file("in/three.txt", "three");
    let archive = place.pack("in", "x.zip", Format::Zip);
    let items = vec![archive.join(r"a\deep"), archive.join(r"a\two.txt")];
    let to = place.folder("out");
    place.done(Task::Copy { items: items.clone(), to });
    assert_eq!(place.tree("out"), ["deep/", "deep/one.txt=one", "two.txt=two"]);

    place.file("other/z.txt", "z");
    let other = place.pack("other", "y.7z", Format::SevenZip);
    place.done(Task::Copy { items, to: other.clone() });
    let to = place.folder("all");
    place.done(extract(&other, to, Layout::Here));
    assert_eq!(place.tree("all"), ["deep/", "deep/one.txt=one", "two.txt=two", "z.txt=z"]);
}

#[test]
fn hostile_entries_are_told_and_the_rest_arrives() {
    let place = Place::new();
    // A tar with one good and one bad name, made by hand.
    let mut tar = Vec::new();
    for name in ["good.txt", "../evil.txt"] {
        let mut header = [0_u8; 512];
        header[..name.len()].copy_from_slice(name.as_bytes());
        header[100..107].copy_from_slice(b"0000644");
        header[124..135].copy_from_slice(b"00000000001");
        header[136..147].copy_from_slice(b"14000000000");
        header[148..156].copy_from_slice(b"        ");
        header[156] = b'0';
        header[257..265].copy_from_slice(b"ustar\x0000");
        let sum: u32 = header.iter().map(|byte| u32::from(*byte)).sum();
        header[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
        tar.extend(header);
        tar.push(b'x');
        tar.resize(tar.len() + 511, 0);
    }
    tar.resize(tar.len() + 1024, 0);
    let archive = place.file("in/x.tar", tar);
    let ran = place.run(extract(&archive, place.folder("in/out"), Layout::Here));
    assert_eq!(place.tree("in/out"), ["good.txt=x"]);
    assert_eq!((ran.failures[0].code, ran.failures[0].to.clone()), ("archive_unsafe_name", None));
    assert!(!place.path("in/evil.txt").exists());
}
