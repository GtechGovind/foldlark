//! Archives as folders, and what is in them as files.

use std::{
    fs,
    os::windows::fs::OpenOptionsExt,
    path::Path,
    time::{Duration, Instant},
};

use backend_core::navigation::{List, Place as Folder};
use backend_engine::{
    Engine,
    drives::Found,
    files::{FolderEvent, Look, Rows},
    media::Preview,
    operations::{Fetched, Question, Reply, Task},
    places::Target,
};
use plugin_api::archives::{Format, How, Password};

use crate::place::{Place, how};

fn names(rows: &Rows) -> Vec<&str> {
    rows.visible.iter().map(|at| rows.items[*at].name.as_str()).collect()
}

fn look(place: &Place, path: &Path) -> Found {
    place.engine().drives.look(vec![path.into()]).unwrap().next_blocking().unwrap().1
}

#[test]
fn an_archive_lists_like_a_folder_and_follows_changes() {
    let place = Place::new();
    place.file("in/a/one.txt", "one");
    place.file("in/two.txt", "two");
    let archive = place.pack("in", "x.zip", Format::Zip);
    let (running, _open) = place.engine().files.open(&Folder::Folder(archive.clone()), Look::default(), None).unwrap();
    let next = || loop {
        match running.next_blocking().unwrap() {
            FolderEvent::Rows(rows) if !rows.is_loading => return rows,
            FolderEvent::Rows(_) => {}
            other => panic!("{other:?}"),
        }
    };
    let rows = next();
    assert_eq!(names(&rows), ["a", "two.txt"]);
    let facts = rows.archive.unwrap();
    assert_eq!(
        (facts.archive, facts.beside.as_path(), facts.can_change),
        (archive.clone(), archive.parent().unwrap(), true)
    );
    place.done(Task::Rename { item: archive.join("two.txt"), name: "three.txt".into() });
    while names(&next()) != ["a", "three.txt"] {}

    let gone = place.engine().files.open(&Folder::Folder(archive.join("no")), Look::default(), None).unwrap();
    let event = gone.0.next_blocking().unwrap();
    assert!(matches!(event, FolderEvent::Failed { code: "not_found", above: Some(above) } if above == archive));
}

#[test]
fn says_what_is_at_a_path() {
    let place = Place::new();
    place.file("in/a/one.txt", "one");
    let archive = place.pack("in", "x.zip", Format::Zip);
    let folder = place.folder("folder.zip");
    assert_eq!(look(&place, &archive), Found::Folder);
    assert_eq!(look(&place, &folder), Found::Folder);
    assert_eq!(look(&place, &archive.join("a")), Found::Folder);
    assert_eq!(look(&place, &archive.join(r"a\one.txt")), Found::Packed);
    assert_eq!(look(&place, &archive.join(r"a\b\c")), Found::Gone { nearest: Some(archive.join("a")) });
    let inside = place.engine().drives.folders_in(archive.clone(), true).unwrap().next_blocking().unwrap().unwrap();
    assert_eq!(inside.folders, [archive.join("a")]);
    let tree = place.engine().drives.all_folders_in(archive.clone(), false).unwrap().next_blocking().unwrap();
    assert_eq!(tree, Ok(vec![archive.join("a")]));
}

#[test]
fn a_typed_text_leads_into_archives() {
    let place = Place::new();
    place.file("in/sub/a.txt", "x");
    let archive = place.pack("in", "all.zip", Format::Zip);
    let places = &place.engine().places;
    let go = |text: &str, here: &Path| places.find(text.into(), Some(here.into())).unwrap().next_blocking().unwrap();
    assert_eq!(go("all.zip", &place.root), Target::Folder(archive.clone()));
    assert_eq!(go("sub", &archive), Target::Folder(archive.join("sub")));
    assert_eq!(go(r"sub\a.txt", &archive), Target::File(archive.join(r"sub\a.txt")));
    assert_eq!(go("nothing", &archive), Target::Gone);
    let offered = |list| {
        let all = places.suggest(list, false).unwrap().next_blocking().unwrap();
        all.into_iter().map(|one| one.name).collect::<Vec<_>>()
    };
    assert_eq!(offered(List::Here(archive.clone())), ["sub"]);
    assert_eq!(offered(List::Here(archive.join("sub"))), ["a.txt"]);
    assert_eq!(offered(List::Folders(archive)), ["sub"]);
}

#[test]
fn an_archive_in_an_archive_opens_and_cannot_be_changed() {
    let place = Place::new();
    place.file("deep/one.txt", "one");
    fs::create_dir(place.path("in")).unwrap();
    place.pack("deep", "in/inner.7z", Format::SevenZip);
    let outer = place.pack("in", "outer.zip", Format::Zip);
    let inner = outer.join("inner.7z");
    assert_eq!(look(&place, &inner), Found::Folder);
    assert_eq!(look(&place, &inner.join("one.txt")), Found::Packed);
    let to = place.folder("out");
    place.done(Task::Copy { items: vec![inner.join("one.txt")], to });
    assert_eq!(place.tree("out"), ["one.txt=one"]);
    let ran = place.run(Task::Delete { items: vec![inner.join("one.txt")], forever: false, ask: false });
    assert_eq!(ran.failures[0].code, "archive_read_only");
}

#[test]
fn a_file_is_taken_out_to_open_or_preview_it() {
    let place = Place::new();
    place.file("in/a/one.txt", "some text");
    let archive = place.pack("in", "x.zip", Format::Zip);
    let item = archive.join(r"a\one.txt");
    let fetch = |reason| place.done(Task::Fetch { items: vec![item.clone()], reason }).fetched;
    let opened = fetch(Fetched::Open);
    assert_eq!(fs::read_to_string(&opened[0]).unwrap(), "some text");
    assert!(fs::metadata(&opened[0]).unwrap().permissions().readonly());
    assert_eq!(fetch(Fetched::Open), opened, "the same copy again");
    let copy = fetch(Fetched::Drag);
    assert!(!fs::metadata(&copy[0]).unwrap().permissions().readonly());

    let preview = place.engine().media.preview(item, 100, 80).unwrap();
    let mut last = None;
    while let Some(next) = preview.next_blocking() {
        last = Some(next);
    }
    assert!(matches!(last, Some(Preview::Text(..))));
    let preview = place.engine().media.preview(archive, 100, 80).unwrap();
    let Some(Preview::Archive(contents)) = preview.next_blocking() else { panic!("no list") };
    assert_eq!(contents.amount("").files, 1);
}

#[test]
fn files_of_a_locked_archive_do_not_stay_in_the_clear() {
    let mut place = Place::new();
    let (open, secret) = (place.file("open.txt", "open"), place.file("secret.txt", "secret"));
    let (usual, locked) = (place.path("usual.zip"), place.path("locked.zip"));
    place.done(Task::Pack { items: vec![open], to: usual.clone(), how: how(Format::Zip) });
    let with_password = How { password: Some(Password("key".into())), ..how(Format::Zip) };
    place.done(Task::Pack { items: vec![secret], to: locked.clone(), how: with_password });
    // Opening protects the file against changes, and it must go all the same.
    let fetch = |place: &Place, archive: &Path, name: &str| {
        let task = Task::Fetch { items: vec![archive.join(name)], reason: Fetched::Open };
        let answer = |_: &Question| Reply::Password(Password("key".into()));
        place.run_with(task, answer).summary.fetched.remove(0)
    };
    let kept = fetch(&place, &usual, "open.txt");
    let clear = fetch(&place, &locked, "secret.txt");
    assert_eq!(fs::read_to_string(&clear).unwrap(), "secret");
    place.engine().lock_archives();
    assert!(!clear.exists() && kept.exists());

    // Another app has it open at the end, so it goes at the next start.
    let clear = fetch(&place, &locked, "secret.txt");
    let busy = fs::OpenOptions::new().read(true).share_mode(1).open(&clear).unwrap();
    place.engine.take().unwrap().close();
    assert!(clear.exists());
    drop(busy);
    // The threads of the last one may take a moment to end.
    let started = Instant::now();
    while clear.exists() {
        Engine::new(&place.path("data")).clean_up();
        assert!(started.elapsed() < Duration::from_secs(20));
    }
    assert!(kept.exists());
}
