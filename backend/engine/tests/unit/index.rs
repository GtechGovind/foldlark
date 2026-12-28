use super::*;
use backend_core::search::Words;
use backend_index::Scope;
use std::{
    fs,
    time::{Duration, Instant},
};

/// Two folders stand for the drives, so no drive of this PC is read.
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> (Self, Indexing) {
        let place = Self(std::env::temp_dir().join(format!("engine-index-{name}-{}", std::process::id())));
        for (drive, files) in [("one", 3), ("two", 2)] {
            fs::create_dir_all(place.0.join(drive)).unwrap();
            (0..files).for_each(|number| fs::write(place.0.join(drive).join(format!("{number}.txt")), "text").unwrap());
        }
        let mut indexing = Indexing::new(&place.0.join("index"));
        let drives = ["one", "two"].map(|drive| place.0.join(drive));
        indexing.find = Arc::new(move |_, found| drives.iter().cloned().for_each(found));
        (place, indexing)
    }

    fn text(&self, drive: &str) -> String {
        self.0.join(drive).display().to_string()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn wait_until(what: &str, right: impl Fn() -> bool) {
    let started = Instant::now();
    while !right() {
        // Catching up reads the list of changes of the whole real drive, which takes long while others write a lot.
        assert!(started.elapsed() < Duration::from_secs(60), "{what}");
        thread::sleep(Duration::from_millis(10));
    }
}

fn names(indexing: &Indexing) -> Vec<(u64, bool)> {
    indexing.info().drives.iter().map(|drive| (drive.names, drive.skipped)).collect()
}

fn is_ready(indexing: &Indexing) -> bool {
    indexing.info().state == IndexState::Ready
}

#[test]
fn it_waits_for_a_quiet_moment_and_a_search_ends_the_wait() {
    let (_place, indexing) = Place::new("quiet");
    indexing.follow(true, Vec::new());
    thread::sleep(Duration::from_millis(300));
    assert_eq!((indexing.info().state, indexing.info().names), (IndexState::Starting, 0));
    indexing.session().unwrap().hurry();
    wait_until("it begins", || is_ready(&indexing));
    let info = indexing.info();
    assert_eq!(names(&indexing), [(3, false), (2, false)]);
    assert_eq!(info.names, 5);
    assert!(info.memory > 0 && info.drives.iter().all(|drive| drive.updated.is_some() && !drive.reading));
}

#[test]
fn turned_off_nothing_is_left_but_the_saved_names_and_they_can_be_deleted() {
    let (place, indexing) = Place::new("off");
    let begin = || {
        indexing.follow(true, Vec::new());
        indexing.session().unwrap().hurry();
        wait_until("it is read", || is_ready(&indexing));
    };
    begin();
    assert!(indexing.forget().is_err(), "it is in use");
    let session = Arc::downgrade(&indexing.session().unwrap());
    let started = Instant::now();
    indexing.follow(false, Vec::new());
    assert!(started.elapsed() < Duration::from_millis(50), "the window never waits");
    assert_eq!((indexing.info().state, indexing.info().names, indexing.info().memory), (IndexState::Off, 0, 0));
    // The session joins all threads of the index and is freed last.
    wait_until("it ends", || session.strong_count() == 0);
    wait_until("what is left is known", || indexing.info().disk > 0);
    assert!(indexing.rebuild().is_err(), "there is nothing to build");
    // Nobody follows the drives any more, so they can be renamed as a whole.
    fs::rename(place.0.join("one"), place.0.join("three")).unwrap();
    fs::rename(place.0.join("three"), place.0.join("one")).unwrap();

    // Turning it on right after turning it off must not mix the two.
    begin();
    indexing.follow(false, Vec::new());
    begin();
    assert_eq!(indexing.info().names, 5);
    indexing.close();
    indexing.forget().unwrap();
    wait_until("it is deleted", || indexing.info().disk == 0 && !place.0.join("index").exists());
}

#[test]
fn a_drive_can_be_left_out_and_taken_back() {
    let (place, indexing) = Place::new("skip");
    // As someone may write it by hand.
    let skip = vec![place.text("two").to_uppercase() + "\\"];
    indexing.follow(true, skip.clone());
    indexing.session().unwrap().hurry();
    wait_until("one is read", || is_ready(&indexing) && names(&indexing) == [(3, false), (0, true)]);
    indexing.follow(true, Vec::new());
    wait_until("both are read", || is_ready(&indexing) && names(&indexing) == [(3, false), (2, false)]);
    wait_until("both are saved", || {
        let saved = fs::read_dir(&indexing.folder).unwrap().flatten();
        let complete = saved.filter(|file| file.path().extension().is_some_and(|ending| ending == "names"));
        complete.count() == 2 && indexing.info().disk == backend_index::saved_size(&indexing.folder)
    });
    let disk = indexing.info().disk;
    indexing.follow(true, skip);
    wait_until("one is left", || names(&indexing) == [(3, false), (0, true)]);
    wait_until("its saved names are gone", || indexing.info().disk < disk);
    let words = Words::parse("txt").unwrap();
    let found = indexing.session().unwrap().index.search(&words, &Scope::Everywhere, 10, &|| false).unwrap();
    assert_eq!(found.total, 3);
}

#[test]
fn building_it_again_reads_everything_anew() {
    let (place, indexing) = Place::new("rebuild");
    indexing.follow(true, vec![place.text("two")]);
    indexing.session().unwrap().hurry();
    wait_until("it is read", || is_ready(&indexing));
    let before = Arc::downgrade(&indexing.session().unwrap());
    indexing.rebuild().unwrap();
    wait_until("the old one is gone", || before.strong_count() == 0);
    wait_until("it is read again", || is_ready(&indexing) && names(&indexing) == [(3, false), (0, true)]);
}

#[test]
fn drives_are_known_by_their_letter() {
    let drive = Path::new("E:\\");
    assert!(["E:", "e:", "E:\\", "e:/"].iter().all(|name| crate::session::is_drive(drive, name)));
    assert!(["", "E", "D:", "E:\\folder"].iter().all(|name| !crate::session::is_drive(drive, name)));
}
