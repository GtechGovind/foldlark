//! Bringing photos from a camera into dated folders.

use std::{
    fs::File,
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, SystemTime},
};

use backend_core::{
    items::{Taken, taken_at},
    operations::journal::OperationKind,
};
use backend_system::{media::time_of, operations::OperationError};

use super::{
    camera::{Camera, Shot, read_file},
    test_place::Place,
    *,
};

fn at(day: i64) -> SystemTime {
    time_of(taken_at(2024, 1, day, 12, 0, 0).unwrap()).unwrap()
}

/// A photo on the memory card in `card`, taken at noon of a day in January 2024.
fn shoot(place: &Place, name: &str, text: &str, day: i64) {
    let path = place.file(&format!("card/DCIM/{name}"), text);
    File::options().write(true).open(path).unwrap().set_modified(at(day)).unwrap();
}

fn import(place: &Place) -> Task {
    Task::Import(Import {
        from: Source::Card(place.path("card")),
        what: What::New { undated: "No date".into() },
        to: place.path("photos"),
    })
}

#[test]
fn new_photos_go_to_the_folder_of_their_day_and_old_ones_are_skipped() {
    let place = Place::new();
    shoot(&place, "100APPLE/IMG_1.jpg", "one", 1);
    shoot(&place, "100APPLE/IMG_2.MOV", "two", 2);
    shoot(&place, "101APPLE/IMG_1.jpg", "other", 1);
    shoot(&place, "100APPLE/index.db", "no photo", 1);
    let ran = place.run(import(&place));
    assert_eq!((ran.summary.done, ran.summary.identical, ran.summary.problem), (3, 0, None));
    let tree = place.tree("photos");
    assert_eq!(tree.len(), 6, "{tree:?}");
    assert!(tree.contains(&"2024/2024-01-02/IMG_2.MOV=two".into()));
    let ones: Vec<_> = tree.iter().filter(|line| line.contains("IMG_1")).map(|line| &line[line.len() - 3..]).collect();
    assert_eq!(ones.len(), 2, "both photos with this name are there: {tree:?}");
    let copied = place.path("photos/2024/2024-01-02/IMG_2.MOV").metadata().unwrap();
    assert_eq!(copied.modified().unwrap(), at(2));
    assert_eq!(place.history().entries[0].kind, OperationKind::Import);

    // One more, and the rest is here already, even when it was sorted in another way meanwhile.
    fs_move(&place, "photos/2024/2024-01-02/IMG_2.MOV", "photos/Best/IMG_2.MOV");
    shoot(&place, "100APPLE/IMG_3.jpg", "three", 3);
    let ran = place.run(import(&place));
    assert_eq!((ran.summary.done, ran.summary.identical), (1, 3));
    let ran = place.run(import(&place));
    assert_eq!((ran.summary.done, ran.summary.identical), (0, 4));
    assert_eq!(place.read("card/DCIM/100APPLE/IMG_1.jpg"), "one", "the camera keeps its photos");
}

fn fs_move(place: &Place, from: &str, to: &str) {
    place.folder(to.rsplit_once('/').unwrap().0);
    std::fs::rename(place.path(from), place.path(to)).unwrap();
}

#[test]
fn a_photo_with_another_date_is_known_by_its_content() {
    let place = Place::new();
    shoot(&place, "a.jpg", "same", 5);
    shoot(&place, "b.jpg", "new!", 5);
    place.file("photos/a.jpg", "same");
    place.file("photos/b.jpg", "old!");
    let ran = place.run(import(&place));
    assert_eq!((ran.summary.done, ran.summary.identical), (1, 1));
    assert_eq!(place.read("photos/2024/2024-01-05/b.jpg"), "new!");
    assert_eq!(place.read("photos/b.jpg"), "old!");
}

#[test]
fn undo_takes_the_new_photos_away_and_nothing_else() {
    let place = Place::with_bin();
    shoot(&place, "a.jpg", "a", 5);
    place.file("photos/2024/2024-01-05/mine.txt", "mine");
    place.run(import(&place));
    assert_eq!(place.read("photos/2024/2024-01-05/a.jpg"), "a");
    let ran = place.run(Task::Undo(None));
    assert_eq!((ran.summary.done, ran.summary.problem), (1, None));
    assert_eq!(place.tree("photos").last().unwrap(), "2024/2024-01-05/mine.txt=mine");
    assert_eq!(place.tree("photos").len(), 3);
    place.run(Task::Redo(None));
    assert_eq!(place.read("photos/2024/2024-01-05/a.jpg"), "a");
}

#[test]
fn a_camera_that_is_not_there_says_so_and_changes_nothing() {
    let place = Place::new();
    let ran = place.run(import(&place));
    assert_eq!((ran.summary.done, ran.summary.problem), (0, Some("drive_gone")));
    place.folder("card");
    assert_eq!(place.run(import(&place)).summary.problem, Some("drive_gone"));
    assert!(!place.path("photos").exists());
}

/// A phone in memory, that goes away or fails after some files.
#[derive(Clone)]
struct Fake {
    shots: Vec<(&'static str, &'static str, Option<Taken>)>,
    /// Files it still gives before it is unplugged.
    left: Arc<AtomicUsize>,
    bad: &'static str,
}

impl Camera for Fake {
    fn shots(&self, _: &What, _: &dyn Fn() -> bool, on_shot: &mut dyn FnMut(Shot)) -> Result<(), OperationError> {
        for (name, text, taken) in &self.shots {
            on_shot(Shot {
                id: (*text).into(),
                name: (*name).into(),
                size: text.len() as u64,
                taken: *taken,
                modified: taken.and_then(time_of),
                below: PathBuf::new(),
            });
        }
        Ok(())
    }

    fn read(&self, shot: &Shot, on_part: &mut dyn FnMut(&[u8]) -> bool) -> Result<bool, OperationError> {
        let half = shot.id.len() / 2;
        on_part(&shot.id.as_bytes()[..half]);
        if self.left.load(Ordering::Relaxed) == 0 || shot.name == self.bad {
            return Err(OperationError::Failed);
        }
        self.left.fetch_sub(1, Ordering::Relaxed);
        Ok(on_part(&shot.id.as_bytes()[half..]))
    }

    fn is_there(&self) -> bool {
        self.left.load(Ordering::Relaxed) > 0
    }
}

fn files(count: usize) -> Arc<AtomicUsize> {
    Arc::new(AtomicUsize::new(count))
}

fn run_fake(place: &Place, camera: &Fake) -> Summary {
    let (operations, to, camera) = (place.operations.clone(), place.path("photos"), camera.clone());
    let import = Import { from: Source::Card(PathBuf::new()), what: What::New { undated: "No date".into() }, to };
    let (_replies, inbox) = channel();
    let running = Running::start("fake", move |events, cancel| {
        let talk = Talk::new(events, cancel, Cancel::default(), inbox);
        let mut worker = Worker::new(&operations, &talk, operations.turns.join(), Care::default());
        if let Err(reason) = worker.import_from(&camera, &import) {
            worker.summary.problem = Some(reason.code());
        }
        worker.summary.problem = worker.summary.problem.or(talk.halted());
        events.send(Event::Finished(worker.summary));
    });
    let running = running.unwrap();
    loop {
        if let Event::Finished(summary) = running.next_blocking().unwrap() {
            return summary;
        }
    }
}

#[test]
fn a_phone_that_is_unplugged_pauses_and_goes_on_later() {
    let place = Place::new();
    let day = taken_at(2024, 1, 5, 9, 0, 0);
    let shots = vec![("1.jpg", "first", day), ("2.jpg", "second", day), ("3.jpg", "third", None)];
    let phone = Fake { shots, left: files(1), bad: "" };
    let summary = run_fake(&place, &phone);
    assert_eq!((summary.done, summary.failed, summary.problem), (1, 0, Some("drive_gone")));
    // Nothing half done is left.
    assert_eq!(place.tree("photos"), ["2024/", "2024/2024-01-05/", "2024/2024-01-05/1.jpg=first"]);

    phone.left.store(9, Ordering::Relaxed);
    let summary = run_fake(&place, &phone);
    assert_eq!((summary.done, summary.identical, summary.problem), (2, 1, None));
    assert_eq!(place.read("photos/2024/2024-01-05/2.jpg"), "second");
    assert_eq!(place.read("photos/No date/3.jpg"), "third");
}

#[test]
fn one_photo_that_cannot_be_read_does_not_stop_the_others() {
    let place = Place::new();
    let day = taken_at(2024, 1, 5, 9, 0, 0);
    let shots = vec![("bad.jpg", "broken", day), ("a:b.jpg", "good", day)];
    let summary = run_fake(&place, &Fake { shots, left: files(9), bad: "bad.jpg" });
    assert_eq!((summary.done, summary.failed, summary.problem), (1, 1, None));
    assert_eq!(place.read("photos/2024/2024-01-05/a_b.jpg"), "good");
}

#[test]
fn what_a_crash_left_goes_with_the_next_import() {
    let place = Place::new();
    shoot(&place, "a.jpg", "a", 5);
    place.file("photos/2024/~undofold-1.part", "half");
    place.file("photos/2024/other.part", "mine");
    place.run(import(&place));
    let tree = place.tree("photos");
    assert!(!tree.iter().any(|line| line.contains("~undofold")) && tree.iter().any(|line| line.contains("other.part")));
}

#[test]
fn a_file_is_read_whole_or_until_it_is_enough() {
    let place = Place::new();
    let path = place.file("a", "text");
    let mut all = Vec::<u8>::new();
    assert_eq!(
        read_file(&path, &mut |part| {
            all.extend(part);
            true
        }),
        Ok(true)
    );
    assert_eq!(all, b"text");
    assert_eq!(read_file(&path, &mut |_| false), Ok(false));
    assert!(read_file(Path::new("gone"), &mut |_| true).is_err());
    assert!(at(2).duration_since(at(1)).unwrap() == Duration::from_secs(86_400));
}
