//! Asks the real program, locked away as in the app, about good, damaged and random files.

#![allow(clippy::unwrap_used, clippy::panic, clippy::expect_used)]

use std::{fs, os::windows::io::AsHandle, sync::LazyLock, time::Duration};

use backend_system::media::SharedMemory;
use plugin_api::{
    Lock, Plugin, PluginError,
    viewer::{Answer, Canvas, File, Found, Kind, Played, Question, SOUND_FRAME, SOUND_RATE, View, What},
};

#[path = "unit/samples.rs"]
mod samples;

const MEMORY: usize = 2 << 30;
const LONG: Duration = Duration::from_secs(30);

/// All tests ask the same program, as the app does.
static VIEWER: LazyLock<Plugin> = LazyLock::new(|| viewer(MEMORY));

fn viewer(memory: usize) -> Plugin {
    // The first argument is the folder for logs. This one is a file, so there are none.
    let program = env!("CARGO_BIN_EXE_foldlark-viewer-host");
    Plugin::at(program.into(), vec![program.into()]).locked(Lock { name: "Foldlark.Test".into(), memory, draws: true })
}

struct Shown {
    file: fs::File,
    id: u64,
    kind: Kind,
    ending: &'static str,
    password: Option<&'static str>,
    canvas: SharedMemory,
    /// The viewer keeps only a few files open, so what must stay open has its own.
    own: Option<Plugin>,
}

impl Shown {
    fn new(bytes: &[u8], kind: Kind, ending: &'static str) -> Self {
        static IDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = IDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let canvas = SharedMemory::new(8 << 20).unwrap();
        Self { file: samples::file(bytes), id, kind, ending, password: None, canvas, own: None }
    }

    fn ask(&self, what: impl Fn(Canvas) -> What) -> Result<Answer, String> {
        self.ask_all(self.own.as_ref().unwrap_or(&VIEWER), what, &mut Vec::new())
    }

    fn ask_all(
        &self,
        viewer: &Plugin,
        what: impl Fn(Canvas) -> What,
        found: &mut Vec<Found>,
    ) -> Result<Answer, String> {
        let question = |handles: &[u64]| Question::About {
            file: File {
                id: self.id,
                handle: handles[0],
                kind: self.kind,
                ending: self.ending.into(),
                password: self.password.map(str::to_owned),
            },
            what: what(Canvas { handle: handles.get(1).copied().unwrap_or_default(), size: self.canvas.size() as u64 }),
        };
        let wants_canvas =
            matches!(what(Canvas { handle: 0, size: 0 }), What::Page { .. } | What::Model { .. } | What::Play { .. });
        let handles = [self.file.as_handle(), self.canvas.as_handle()];
        let handles = if wants_canvas { &handles[..] } else { &handles[..1] };
        let answer = viewer.call_with(handles, &question, LONG, &|| false, &mut |part| found.push(part));
        answer.map_err(|error| if let PluginError::Failed(code) = error { code } else { format!("{error:?}") })
    }

    fn open(&self) -> Result<Answer, String> {
        self.ask(|_| What::Open)
    }

    fn draw(&self, page: u32, width: u32) -> (u32, u32, Vec<u8>) {
        match self.ask(|canvas| What::Page { page, width, canvas }).unwrap() {
            Answer::Drawn { width, height } => {
                (width, height, self.canvas.read(0, width as usize * height as usize * 4).unwrap())
            }
            other => panic!("{other:?}"),
        }
    }

    fn play(&self, seek: Option<f64>) -> Played {
        let play = |canvas| What::Play { seek, width: 128, height: 128, canvas };
        match self.ask(play).unwrap() {
            Answer::Played(played) => played,
            other => panic!("{other:?}"),
        }
    }
}

fn dark(pixels: &[u8]) -> usize {
    pixels.as_chunks::<4>().0.iter().filter(|pixel| pixel[1] < 128).count()
}

#[test]
fn pdf_pages_with_their_text() {
    let pdf = Shown::new(&samples::pdf(&["first page", "second page"]), Kind::Pdf, "pdf");
    let Answer::Pages(pages) = pdf.open().unwrap() else { panic!() };
    assert_eq!(pages.len(), 2);
    assert!((pages[0].0 / pages[0].1 - 2.).abs() < 0.01, "{pages:?}");
    let (width, height, pixels) = pdf.draw(1, 400);
    assert_eq!((width, height), (400, 200));
    assert!(dark(&pixels) > 100);

    let Answer::Letters(lines) = pdf.ask(|_| What::Letters { page: 1 }).unwrap() else { panic!() };
    assert_eq!(lines[0].text, "second page");
    // The letters are drawn where the text says that they are.
    let line = &lines[0];
    let inside = |at: usize| {
        let (x, y) = ((at % 400) as f32 / 400., (at / 400) as f32 / 200.);
        x >= line.edges[0] - 0.01 && x <= line.edges[11] + 0.01 && y >= line.top && y <= line.bottom
    };
    let outside = pixels.as_chunks::<4>().0.iter().enumerate().filter(|(at, pixel)| pixel[1] < 128 && !inside(*at));
    assert_eq!(outside.count(), 0);

    let mut found = Vec::new();
    pdf.ask_all(&VIEWER, |_| What::Find { words: "PAGE".into() }, &mut found).unwrap();
    found.retain(|found| !found.places.is_empty());
    assert_eq!(found, [Found { page: 0, places: vec![(0, 6, 10)] }, Found { page: 1, places: vec![(0, 7, 11)] }]);
}

#[test]
fn a_password_opens_a_protected_pdf() {
    let mut pdf = Shown::new(include_bytes!("files/protected.pdf"), Kind::Pdf, "pdf");
    assert_eq!(pdf.open().unwrap_err(), "needs_password");
    pdf.password = Some("wrong");
    assert_eq!(pdf.open().unwrap_err(), "wrong_password");
    pdf.password = Some("open");
    assert!(matches!(pdf.open(), Ok(Answer::Pages(_))));
    assert!(dark(&pdf.draw(0, 300).2) > 50);
}

#[test]
fn fonts_show_their_letters() {
    let font = Shown::new(&fs::read("C:/Windows/Fonts/consola.ttf").unwrap(), Kind::Font, "ttf");
    let Answer::Pages(pages) = font.open().unwrap() else { panic!() };
    assert!(pages.len() > 5);
    for page in [0, 1] {
        assert!(dark(&font.draw(page, 600).2) > 1000);
    }
    let Answer::Letters(lines) = font.ask(|_| What::Letters { page: 0 }).unwrap() else { panic!() };
    assert_eq!(lines[0].text, "Consolas Regular");
    assert!(lines[0].edges.is_sorted() && lines[0].edges[0] < 0.1);
}

#[test]
fn icons_show_every_size() {
    let icon = Shown::new(&samples::icon(&[16, 48, 32]), Kind::Icon, "ico");
    let Answer::Sizes(sizes) = icon.open().unwrap() else { panic!() };
    assert_eq!(sizes, [(48, 48), (32, 32), (16, 16)]);
    let (width, height, pixels) = icon.draw(2, 0);
    assert_eq!((width, height, &pixels[..4]), (16, 16, &[0, 0, 255, 255][..]));

    // A mouse pointer is the same, with another number at its beginning.
    let mut pointer = samples::icon(&[32]);
    pointer[2] = 2;
    let Answer::Sizes(sizes) = Shown::new(&pointer, Kind::Icon, "cur").open().unwrap() else { panic!() };
    assert_eq!(sizes, [(32, 32)]);
}

#[test]
fn models_turn() {
    let model = Shown::new(&samples::stl(), Kind::Model, "stl");
    assert!(matches!(model.open(), Ok(Answer::Model { triangles: 4 })));
    let look = |around| {
        let view = View { around, above: 0.3, zoom: 1. };
        model.ask(|canvas| What::Model { view, width: 100, height: 100, canvas }).unwrap();
        model.canvas.read(0, 40_000).unwrap()
    };
    assert_ne!(look(0.), look(1.));
}

#[test]
fn sound_plays_and_jumps() {
    let sound = Shown { own: Some(viewer(MEMORY)), ..Shown::new(&samples::wav(5), Kind::Media, "wav") };
    let next = |canvas| What::Play { seek: None, width: 0, height: 0, canvas };
    assert_eq!(sound.ask(next).unwrap_err(), "not_open");
    let Answer::Media { seconds, picture, has_sound } = sound.open().unwrap() else { panic!() };
    assert!((seconds - 5.).abs() < 0.1 && picture.is_none() && has_sound);
    let (mut at, mut bytes) = (0., 0);
    loop {
        let played = sound.play(None);
        if let Some((start, count)) = played.sound {
            assert!((start - at).abs() < 0.05, "{start} {at}");
            at = start + f64::from(count) / f64::from(SOUND_RATE * SOUND_FRAME as u32);
            bytes += count as usize;
        }
        if played.is_end {
            break;
        }
    }
    assert!((bytes as f64 / (SOUND_FRAME as f64 * f64::from(SOUND_RATE)) - 5.).abs() < 0.1);
    let played = sound.play(Some(3.));
    let (start, _) = played.sound.or_else(|| sound.play(None).sound).unwrap();
    assert!((2.7..3.3).contains(&start), "{start}");
}

/// The grey of each picture says when it is shown.
#[test]
fn video_jumps_to_any_point() {
    let video = Shown::new(include_bytes!("files/clock.mp4"), Kind::Media, "mp4");
    let video = Shown { own: Some(viewer(MEMORY)), ..video };
    let Answer::Media { seconds, picture, has_sound } = video.open().unwrap() else { panic!() };
    assert!((seconds - 4.).abs() < 0.2 && picture == Some((128, 72)) && has_sound);
    let first = |seek| {
        let mut played = video.play(Some(seek));
        while played.picture.is_none() {
            assert!(!played.is_end);
            played = video.play(None);
        }
        let (at, width, height) = played.picture.unwrap();
        assert_eq!((width, height), (128, 72));
        (at, video.canvas.read(0, 4).unwrap()[0])
    };
    for (seek, grey) in [(0., 20.), (3.25, 180.), (1.5, 95.), (3.95, 215.)] {
        let (at, shown) = first(seek);
        assert!((at - seek).abs() < 0.11, "{at} {seek}");
        assert!((f64::from(shown) - grey).abs() < 9., "{shown} {grey}");
    }
    let mut last = video.play(None);
    while !last.is_end {
        last = video.play(None);
    }
}

/// Whatever is in a file, the answer is a short code, and the next file opens.
#[test]
fn damaged_files_only_give_a_message() {
    let font = fs::read("C:/Windows/Fonts/consola.ttf").unwrap();
    let good: [(Kind, &'static str, Vec<u8>); 6] = [
        (Kind::Pdf, "pdf", samples::pdf(&["some text"])),
        (Kind::Font, "ttf", font),
        (Kind::Icon, "ico", samples::icon(&[16, 32])),
        (Kind::Model, "stl", samples::stl()),
        (Kind::Media, "mp4", include_bytes!("files/clock.mp4").to_vec()),
        (Kind::Media, "wav", samples::wav(1)),
    ];
    for (kind, ending, bytes) in good {
        let mut files = vec![Vec::new(), vec![0; 5000]];
        files.extend([10, 200, 5000].map(|size| samples::random(size as u64 + 7, size)));
        files.extend([3, 9, 20].map(|part| bytes[..bytes.len() * part / 21].to_vec()));
        // Whole, but with some wrong bytes.
        files.extend((1..6).map(|seed| {
            let mut bytes = bytes.clone();
            for place in samples::random(seed, 40).chunks(2) {
                let at = usize::from(place[0]) * bytes.len() / 256;
                bytes[at] = place[1];
            }
            bytes
        }));
        for (at, bytes) in files.iter().enumerate() {
            let file = Shown::new(bytes, kind, ending);
            let answer = file.open();
            let is_good = answer.as_ref().is_ok_and(|_| at > 4);
            let is_code = answer.as_ref().is_err_and(|code| {
                matches!(code.as_str(), "damaged" | "no_media_codec" | "too_much_memory" | "needs_password")
            });
            assert!(is_good || is_code, "{ending} {at}: {answer:?}");
            if is_good {
                // It may fail, but only with a code.
                let look = |canvas| match kind {
                    Kind::Media => What::Play { seek: Some(0.5), width: 64, height: 64, canvas },
                    Kind::Model => {
                        What::Model { view: View { around: 0., above: 0., zoom: 1. }, width: 64, height: 64, canvas }
                    }
                    _ => What::Page { page: 0, width: 64, canvas },
                };
                let shown = file.ask(look);
                assert!(
                    shown.as_ref().is_ok() || !shown.as_ref().unwrap_err().contains(' '),
                    "{ending} {at}: {shown:?}"
                );
                let _ = file.ask(|_| What::Letters { page: 0 });
            }
        }
        assert!(Shown::new(&bytes, kind, ending).open().is_ok(), "{ending}");
    }
}

#[test]
fn a_file_that_wants_too_much_memory_is_stopped() {
    // Many corners in a short text.
    let mut model = b"v 0 0 0\nv 1 0 0\nv 0 1 0\n".to_vec();
    model.extend(b"v 1 1 1\n".repeat(3_000_000));
    model.extend(b"f 1 2 3\n");
    let small = viewer(64 << 20);
    let file = Shown::new(&model, Kind::Model, "obj");
    let answer = file.ask_all(&small, |_| What::Open, &mut Vec::new());
    assert_eq!(answer.unwrap_err(), "too_much_memory");
    // The next one is fine again.
    let file = Shown::new(&samples::stl(), Kind::Model, "stl");
    assert!(file.ask_all(&small, |_| What::Open, &mut Vec::new()).is_ok());
}

#[test]
fn closed_files_and_wrong_questions() {
    let icon = Shown::new(&samples::icon(&[16]), Kind::Icon, "ico");
    icon.open().unwrap();
    let close = VIEWER.call(&Question::Close(icon.id), LONG, &|| false, &mut |_: Found| ());
    assert!(matches!(close, Ok(Answer::Done)));
    // The file comes along with every question, so it opens again.
    icon.draw(0, 0);
    let wrong = icon.ask(|canvas| What::Page { page: 99, width: 0, canvas });
    assert_eq!(wrong.unwrap_err(), "not_found");
    assert_eq!(icon.ask(|_| What::Letters { page: 0 }).unwrap_err(), "not_supported");
}
