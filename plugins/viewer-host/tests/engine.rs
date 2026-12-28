//! The engine and the real program together, as in the app.

#![allow(clippy::unwrap_used, clippy::panic, clippy::expect_used)]

use std::{
    fs,
    path::PathBuf,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use backend_engine::{
    Engine, Running,
    media::{FIRST_VIEW, PlayEvent, Preview},
};

#[path = "unit/samples.rs"]
mod samples;

/// A folder with its own copy of the app's data, and the program beside us, where the app looks for it.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        static COPIED: Mutex<bool> = Mutex::new(false);
        let mut copied = COPIED.lock().unwrap_or_else(PoisonError::into_inner);
        if !*copied {
            let beside = std::env::current_exe().unwrap().with_file_name("undofold-viewer-host.exe");
            fs::copy(env!("CARGO_BIN_EXE_undofold-viewer-host"), beside).unwrap();
            *copied = true;
        }
        let folder = std::env::temp_dir().join(format!("viewer-engine-test-{}-{name}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    fn engine(&self) -> Engine {
        Engine::new(&self.0.join("data"))
    }

    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        fs::write(self.0.join(name), bytes).unwrap();
        self.0.join(name)
    }

    fn open(&self, engine: &Engine, name: &str, bytes: &[u8]) -> Preview {
        engine.media.preview(self.file(name, bytes), 600, 80).unwrap().next_blocking().unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // A closed file may stay open in the program for a moment.
        for _ in 0..50 {
            if fs::remove_dir_all(&self.0).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

fn one<T: Send + 'static>(running: std::io::Result<Running<T>>) -> T {
    running.unwrap().next_blocking().unwrap()
}

#[test]
fn pages_are_drawn_read_and_searched() {
    let folder = Folder::new("pages");
    let engine = folder.engine();
    let Preview::Pages(pages) = folder.open(&engine, "a.pdf", &samples::pdf(&["one", "two", "one more"])) else {
        panic!()
    };
    assert_eq!(pages.sizes.len(), 3);
    let picture = one(engine.media.page(&pages, 0, 333)).unwrap();
    assert_eq!((picture.width, picture.height), (333, 167));
    assert_eq!(one(engine.media.letters(&pages, 2))[0].text, "one more");
    let found = engine.media.find(&pages, "ONE".into()).unwrap();
    let found: Vec<_> = std::iter::from_fn(|| found.next_blocking()).map(|found| found.page).collect();
    assert_eq!(found, [0, 2]);
    // Others can delete it while it is shown.
    fs::remove_file(folder.0.join("a.pdf")).unwrap();
    assert!(one(engine.media.page(&pages, 1, 100)).is_ok());
}

#[test]
fn a_password_is_asked_for_until_it_fits() {
    let folder = Folder::new("password");
    let engine = folder.engine();
    let file = include_bytes!("files/protected.pdf");
    assert!(matches!(folder.open(&engine, "p.pdf", file), Preview::Password { is_wrong: false }));
    let unlock = |password: &str| one(engine.media.unlock(folder.0.join("p.pdf"), password.into()));
    assert!(matches!(unlock("no"), Preview::Password { is_wrong: true }));
    let Preview::Pages(pages) = unlock("open") else { panic!() };
    assert_eq!(one(engine.media.letters(&pages, 0))[0].text, "secret");
    // Nothing remembers it.
    assert!(matches!(folder.open(&engine, "p.pdf", file), Preview::Password { is_wrong: false }));
}

#[test]
fn icons_models_and_first_looks() {
    let folder = Folder::new("looks");
    let engine = folder.engine();
    let Preview::Sizes(sizes) = folder.open(&engine, "a.ico", &samples::icon(&[16, 32])) else { panic!() };
    assert_eq!(sizes.iter().map(|picture| picture.width).collect::<Vec<_>>(), [32, 16]);
    let Preview::Model(model) = folder.open(&engine, "a.stl", &samples::stl()) else { panic!() };
    assert_eq!(model.triangles, 4);
    let picture = one(engine.media.model(&model, FIRST_VIEW, (90, 60))).unwrap();
    assert_eq!((picture.width, picture.height), (90, 60));
    // Not a model, although the name says so.
    assert!(matches!(folder.open(&engine, "a.obj", &[0x64, 0x86, 0, 0]), Preview::Problem("no_preview")));

    folder.file("v.mp4", include_bytes!("files/clock.mp4"));
    folder.file("b.pdf", &samples::pdf(&["x"]));
    for (name, width) in [("a.stl", 200), ("v.mp4", 128), ("b.pdf", 200)] {
        let look = one(engine.media.first_look(folder.0.join(name), 200, 30));
        assert!(matches!(look, Preview::Sharp(picture) if picture.width == width), "{name}");
    }
}

#[test]
fn damaged_files_only_give_a_reason() {
    let folder = Folder::new("damaged");
    let engine = folder.engine();
    for (at, name) in ["a.pdf", "a.ttf", "a.stl", "a.mp4", "a.wav", "a.glb", "a.woff2"].into_iter().enumerate() {
        for bytes in [Vec::new(), samples::random(at as u64 + 1, 3000)] {
            assert!(matches!(folder.open(&engine, name, &bytes), Preview::Problem(_)), "{name}");
        }
    }
    assert!(matches!(folder.open(&engine, "good.pdf", &samples::pdf(&["x"])), Preview::Pages(_)));
}

/// Silent, and in step with the time.
#[test]
fn a_video_plays_jumps_and_rests() {
    let folder = Folder::new("play");
    let engine = folder.engine();
    let Preview::Media(media) = folder.open(&engine, "v.mp4", include_bytes!("files/clock.mp4")) else { panic!() };
    let (player, events) = engine.media.play(&media, (128, 128), 0.).unwrap();
    // Paused, it shows its first picture and nothing more.
    assert!(matches!(events.next_blocking(), Some(PlayEvent::Picture(at, _)) if at < 0.2));

    player.seek(2.);
    assert!(matches!(events.next_blocking(), Some(PlayEvent::Picture(at, _)) if (1.8..2.2).contains(&at)));
    let started = Instant::now();
    player.play();
    let (mut pictures, mut last) = (0, 0.);
    loop {
        match events.next_blocking().unwrap() {
            PlayEvent::Picture(at, picture) => {
                assert!(at >= last && picture.width == 128, "{at} {last}");
                (pictures, last) = (pictures + 1, at);
            }
            PlayEvent::At(_) => {}
            PlayEvent::End => break,
            PlayEvent::Problem(code) => panic!("{code}"),
        }
    }
    let took = started.elapsed().as_secs_f64();
    // Two seconds of film. A busy PC takes longer, but it never hurries.
    assert!((1.7..10.).contains(&took), "{took}");
    assert!(pictures >= 10 && last > 3.7, "{pictures} {last}");

    // Playing again begins at the start.
    player.play();
    loop {
        if let PlayEvent::Picture(at, _) = events.next_blocking().unwrap() {
            assert!(at < 0.5, "{at}");
            break;
        }
    }
    player.pause();
    std::thread::sleep(Duration::from_millis(300));
    while events.is_waiting() {
        events.next_blocking();
    }
    // Paused, nothing is unpacked and nothing is sent.
    std::thread::sleep(Duration::from_millis(500));
    assert!(!events.is_waiting());
    drop(player);
    while let Some(event) = events.next_blocking() {
        assert!(!matches!(event, PlayEvent::Problem(_)));
    }
}
