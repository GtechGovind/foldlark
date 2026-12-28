//! Making archives and changing what is in them.

use std::{fs, os::windows::fs::OpenOptionsExt, time::Duration};

use backend_core::{
    items::ItemKind,
    operations::{LinkKind, conflicts::Answer, journal::OperationKind},
};
use backend_engine::operations::{Event, Layout, Question, Reply, Task};
use plugin_api::archives::{Format, How};

use crate::place::{Place, how};

impl Place {
    /// What is in an archive now.
    fn inside(&self, archive: &std::path::Path) -> Vec<String> {
        let to = self.folder("look inside");
        self.done(Task::Extract { archives: vec![archive.into()], to: to.clone(), layout: Layout::Here });
        let tree = self.tree("look inside");
        fs::remove_dir_all(to).unwrap();
        tree
    }
}

#[test]
fn adds_renames_makes_and_deletes_like_in_a_folder() {
    let place = Place::new();
    place.file("in/a/one.txt", "one");
    place.file("in/two.txt", "two");
    let new = place.file("new.txt", "new");
    for format in [Format::Zip, Format::SevenZip, Format::TarZst] {
        let archive = place.pack("in", &format!("x{}", format.ending()), format);
        place.done(Task::Copy { items: vec![new.clone()], to: archive.join("a") });
        place.done(Task::Rename { item: archive.join("two.txt"), name: "TWO.txt".into() });
        let made =
            place.done(Task::New { inside: archive.clone(), name: "a".into(), kind: ItemKind::Folder }).made.unwrap();
        assert_eq!(made, archive.join("a (2)"));
        place.done(Task::Delete { items: vec![archive.join(r"a\one.txt")], forever: false, ask: false });
        assert_eq!(place.inside(&archive), ["TWO.txt=two", "a (2)/", "a/", "a/new.txt=new"]);
    }
}

#[test]
fn many_names_change_as_one_step_of_undo() {
    let place = Place::new();
    for name in ["a.txt", "b.txt", "c.txt", "sub/x.txt"] {
        place.file(&format!("in/{name}"), name);
    }
    let archive = place.pack("in", "x.zip", Format::Zip);
    let many = |pairs: &[(&str, &str)]| {
        Task::RenameMany(pairs.iter().map(|(from, to)| (archive.join(from), (*to).to_owned())).collect())
    };
    let before = place.inside(&archive);

    // A name that is taken stops all, before the archive is touched.
    let clash = many(&[("a.txt", "new.txt"), ("b.txt", "C.txt"), ("gone.txt", "x")]);
    assert_eq!(place.refused(clash), (Some("names_clash"), vec!["name_taken", "not_found"]));
    assert_eq!(place.inside(&archive), before);

    // Two swap their names, and a folder changes together with what is in it.
    let swap = many(&[("a.txt", "b.txt"), ("b.txt", "a.txt"), ("sub", "folder"), (r"sub\x.txt", "y.txt")]);
    place.done(swap.clone());
    place.done(Task::Undo(None));
    assert_eq!(place.inside(&archive), before);
    place.done(swap);
    assert_eq!(
        place.inside(&archive),
        ["a.txt=b.txt", "b.txt=a.txt", "c.txt=c.txt", "folder/", "folder/y.txt=sub/x.txt"]
    );
}

#[test]
fn work_that_needs_files_on_the_disk_says_so() {
    let place = Place::new();
    place.file("in/a.jpg", "a");
    let archive = place.pack("in", "x.zip", Format::Zip);
    let item = archive.join("a.jpg");
    let tasks = [Task::Split { item: item.clone(), size: 1 }, Task::Join(item)];
    for task in tasks {
        assert_eq!(place.refused(task), (Some("in_archive"), vec![]));
    }
    // The archive itself is a file like any other.
    place.done(Task::Split { item: archive.clone(), size: 100 });
}

#[test]
fn asks_about_names_that_are_there() {
    let place = Place::new();
    place.file("in/a/one.txt", "one");
    let archive = place.pack("in", "x.zip", Format::Zip);
    place.file("more/a/one.txt", "other");
    place.file("more/a/two.txt", "two");
    let task = Task::Copy { items: vec![place.path("more/a")], to: archive.clone() };
    let answer = |answer| {
        let ran = place.run_with(task.clone(), |question| {
            let Question::Conflict { conflict, .. } = question else { panic!("{question:?}") };
            assert!(conflict.to.starts_with(&archive));
            Reply::Conflict { answer, same_for_the_rest: true }
        });
        assert_eq!(ran.failures, []);
        place.inside(&archive)
    };
    assert_eq!(answer(Answer::Skip), ["a/", "a/one.txt=one", "a/two.txt=two"]);
    let both = ["a/", "a/one (2).txt=other", "a/one.txt=one", "a/two (2).txt=two", "a/two.txt=two"];
    assert_eq!(answer(Answer::KeepBoth), both);
    let replaced = ["a/", "a/one (2).txt=other", "a/one.txt=other", "a/two (2).txt=two", "a/two.txt=two"];
    assert_eq!(answer(Answer::Replace), replaced);
}

#[test]
fn moving_in_and_undo_bring_everything_back() {
    let place = Place::new();
    place.file("in/one.txt", "one");
    let archive = place.pack("in", "x.zip", Format::Zip);
    let two = place.file("two.txt", "two");
    let before = fs::read(&archive).unwrap();
    place.done(Task::Move { items: vec![two.clone()], to: archive.clone() });
    assert!(!two.exists());
    let history = place.engine().operations.history(9).unwrap().next_blocking().unwrap().unwrap();
    assert_eq!((history.entries[0].kind, &history.entries[0].example), (OperationKind::ChangeArchive, &archive));
    place.done(Task::Undo(None));
    assert_eq!(fs::read(&archive).unwrap(), before);
    assert_eq!(fs::read_to_string(&two).unwrap(), "two");
    place.done(Task::Redo(None));
    assert!(!two.exists());
    assert_eq!(place.inside(&archive), ["one.txt=one", "two.txt=two"]);
}

#[test]
fn a_change_that_fails_leaves_the_old_archive() {
    let place = Place::new();
    place.file("in/one.txt", "one");
    let archive = place.pack("in", "x.zip", Format::Zip);
    let before = fs::read(&archive).unwrap();
    let busy = place.file("busy.txt", "busy");
    let open = fs::File::options().read(true).share_mode(0).open(&busy).unwrap();
    let ran = place.run(Task::Move { items: vec![busy.clone()], to: archive.clone() });
    assert_eq!((ran.failures.len(), ran.failures[0].code), (1, "in_use"));
    drop(open);
    assert!(busy.exists());

    // Damaged in the middle: reading it all fails, so nothing takes its place.
    let mut damaged = before.clone();
    let at = damaged.windows(7).position(|part| part == b"one.txt").unwrap() + 7;
    damaged[at..at + 4].fill(0xff);
    let bad = place.file("bad.zip", &damaged);
    let ran = place.run(Task::New { inside: bad.clone(), name: "x".into(), kind: ItemKind::Folder });
    assert_eq!(ran.failures.len(), 1, "{:?}", ran.failures);
    assert_eq!(fs::read(&bad).unwrap(), damaged);
    assert_eq!(place.tree("").iter().filter(|name| name.starts_with("bad")).count(), 1);
}

#[test]
fn packs_beside_a_taken_name_and_in_parts() {
    let place = Place::new();
    let one = place.file("one.txt", "one");
    let there = place.file("x.zip", "mine");
    let task = Task::Pack { items: vec![one.clone()], to: there.clone(), how: how(Format::Zip) };
    place.run_with(task, |_| Reply::Conflict { answer: Answer::KeepBoth, same_for_the_rest: false });
    assert_eq!(fs::read_to_string(&there).unwrap(), "mine");
    assert_eq!(place.inside(&place.path("x (2).zip")), ["one.txt=one"]);

    let how = How { part_size: Some(60), ..how(Format::Zip) };
    let made = place.done(Task::Pack { items: vec![one.clone()], to: place.path("parts.zip"), how }).made.unwrap();
    assert_eq!(made, place.path("parts.zip.001"));
    assert_eq!(place.inside(&made), ["one.txt=one"]);
    // One part is a normal archive.
    let how = How { part_size: Some(1 << 20), ..crate::place::how(Format::Zip) };
    let made = place.done(Task::Pack { items: vec![one], to: place.path("one.zip"), how }).made.unwrap();
    assert_eq!(made, place.path("one.zip"));
    assert_eq!(place.inside(&made), ["one.txt=one"]);
}

#[test]
fn an_archive_never_goes_into_itself() {
    let place = Place::new();
    place.file("in/one.txt", "one");
    let archive = place.pack("in", "in/x.zip", Format::Zip);
    for item in [archive.clone(), place.path("in")] {
        let ran = place.run(Task::Copy { items: vec![item], to: archive.clone() });
        assert_eq!(ran.failures[0].code, "into_itself");
    }
}

#[test]
fn copied_content_goes_in_and_links_do_not() {
    let place = Place::new();
    place.file("in/one.txt", "one");
    let archive = place.pack("in", "x.zip", Format::Zip);
    let save = Task::Save { inside: archive.clone(), name: "Text.txt".into(), content: b"words".as_slice().into() };
    assert_eq!(place.done(save).made, Some(archive.join("Text.txt")));
    assert_eq!(place.inside(&archive), ["Text.txt=words", "one.txt=one"]);
    let kind = LinkKind::Shortcut;
    let (file, inner) = (place.file("a.txt", "a"), archive.join("one.txt"));
    for task in [
        Task::Link { items: vec![file], to: archive.clone(), kind },
        Task::Link { items: vec![inner.clone()], to: place.folder("to"), kind },
        Task::Gather { items: vec![inner], name: "New".into() },
    ] {
        let job = place.engine().operations.start(task).unwrap();
        let last = std::iter::from_fn(|| job.next_blocking()).last();
        assert!(matches!(last, Some(Event::Finished(end)) if end.done == 0 && end.problem == Some("not_supported")));
    }
    assert_eq!(place.inside(&archive), ["Text.txt=words", "one.txt=one"]);
}

#[test]
fn a_paused_pack_stands_still_and_goes_on() {
    let place = Place::new();
    // Nothing that packs well, so that it takes a while.
    let mut seed = 1_u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 24) as u8
    };
    let large: Vec<u8> = (0..16 << 20).map(|_| noise()).collect();
    let item = place.file("in/large.bin", &large);
    let to = place.path("x.7z");
    let job =
        place.engine().operations.start(Task::Pack { items: vec![item], to: to.clone(), how: how(Format::SevenZip) });
    let job = job.unwrap();
    while !matches!(job.next_blocking(), Some(Event::Progress(now)) if now.bytes_done > 0) {}
    job.pause(true);
    std::thread::sleep(Duration::from_millis(500));
    let size = || fs::read_dir(&place.root).unwrap().map(|file| file.unwrap().metadata().unwrap().len()).sum::<u64>();
    let before = size();
    std::thread::sleep(Duration::from_secs(1));
    assert!(!to.exists() && size() == before);
    job.pause(false);
    while job.next_blocking().is_some() {}
    assert!(to.exists());
    place.done(Task::Test(vec![to]));
}
