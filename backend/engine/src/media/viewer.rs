//! Asks the locked program that opens risky files. Nothing it answers is believed before it is checked.

use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::Duration,
};

use backend_core::logs::{Job, events::VIEWER_OPEN};
use backend_system::media::{PreviewFile, SharedMemory};
use plugin_api::{
    Lock, Plugin, PluginError,
    viewer::{Answer, Canvas, File, Found, Kind, Line, MAX_FOUND, MAX_PAGES, Question, View, What},
};

use super::{Picture, open::kind_of};
use crate::{Cancel, Shared};

/// Enough for any file that one looks at. One picture of a 4K video needs most of it.
const MEMORY: usize = 2 << 30;
/// Large models take a while. The user can always go on to another file.
const LONG: Duration = Duration::from_secs(60);
/// The most points of a picture, as in the program.
const MOST_POINTS: f64 = (48 << 20) as f64;

/// The program, and numbers for the files in it.
pub struct Viewer {
    plugin: Plugin,
    next: AtomicU64,
}

/// A file that the program shows. It is closed when the last copy is dropped. Until then others can still change,
/// move and delete it.
#[derive(Clone)]
pub struct OpenFile(Arc<Opened>);

struct Opened {
    viewer: Arc<Viewer>,
    file: PreviewFile,
    id: u64,
    kind: Kind,
    ending: String,
    /// Only here, and never written anywhere.
    password: Option<String>,
}

/// What the program says about a file that it opened.
pub enum Facts {
    /// The size of each page.
    Pages(Vec<(f32, f32)>),
    Sizes(Vec<(u32, u32)>),
    Model {
        triangles: u64,
    },
    Media(Playable),
}

/// What is known about a sound or a video.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Playable {
    /// 0 when the file does not say it.
    pub seconds: f64,
    /// The size of the picture. A sound has none.
    pub picture: Option<(u32, u32)>,
    pub has_sound: bool,
}

impl Viewer {
    pub fn new(shared: &Shared) -> Self {
        let lock = Lock { name: "Foldlark.Locked".into(), memory: MEMORY, draws: true };
        Self { plugin: Plugin::new("viewer-host", &shared.data).locked(lock), next: AtomicU64::new(1) }
    }

    /// Opens a file, unless its name says that the program is not needed for it. An error is a short fixed reason.
    pub fn open(
        self: &Arc<Self>,
        path: &Path,
        password: Option<String>,
        cancel: &Cancel,
    ) -> Option<Result<(OpenFile, Facts), &'static str>> {
        let ending = path.extension()?.to_string_lossy().to_ascii_lowercase();
        let kind = kind_of(&ending)?;
        let file = match PreviewFile::open(path) {
            Ok(file) => file,
            Err(error) => return Some(Err(error.code())),
        };
        if ending == "ts" && !is_video_stream(&file) {
            return None;
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let file = OpenFile(Arc::new(Opened { viewer: self.clone(), file, id, kind, ending, password }));
        let job = Job::start(VIEWER_OPEN);
        let answer = file.ask(|_| What::Open, None, &mut |_| (), cancel).and_then(|answer| facts(kind, answer));
        match &answer {
            Ok(_) => job.done(None),
            Err("stopped") => drop(job),
            Err(code) => job.failed(code),
        }
        Some(answer.map(|facts| (file, facts)))
    }
}

/// The ending belongs to a kind of video and to a programming language.
fn is_video_stream(file: &PreviewFile) -> bool {
    const PACKET: u64 = 188;
    const SIGN: u8 = 0x47;
    let is_sign = |at| {
        let mut byte = [0];
        file.read_at(at, &mut byte).is_ok_and(|got| got == 1) && byte[0] == SIGN
    };
    is_sign(0) && is_sign(PACKET)
}

impl OpenFile {
    pub(super) fn ask(
        &self,
        what: impl Fn(Canvas) -> What,
        canvas: Option<&SharedMemory>,
        found: &mut dyn FnMut(Found),
        cancel: &Cancel,
    ) -> Result<Answer, &'static str> {
        use std::os::windows::io::AsHandle;
        let opened = &*self.0;
        let question = |handles: &[u64]| {
            let handle = |at: usize| handles.get(at).copied().unwrap_or_default();
            let canvas = Canvas { handle: handle(1), size: canvas.map_or(0, |canvas| canvas.size() as u64) };
            let (ending, password) = (opened.ending.clone(), opened.password.clone());
            let file = File { id: opened.id, handle: handle(0), kind: opened.kind, ending, password };
            Question::About { file, what: what(canvas) }
        };
        let handles: Vec<_> = [opened.file.as_handle()].into_iter().chain(canvas.map(AsHandle::as_handle)).collect();
        let answer = opened.viewer.plugin.call_with(&handles, &question, LONG, &|| cancel.is_stopped(), found);
        answer.map_err(|error| code(&error))
    }

    /// Draws a page, or one size of an icon. `most` is the number of points that it may have.
    pub(super) fn page(&self, page: u32, width: u32, shape: f32, cancel: &Cancel) -> Result<Picture, &'static str> {
        // One row more than needed, because both sides round.
        let points = (f64::from(width) * (f64::from(width) * f64::from(shape) + 2.)).clamp(1., MOST_POINTS);
        self.draw(points as usize, |canvas| What::Page { page, width, canvas }, cancel)
    }

    pub(super) fn model(&self, view: View, size: (u32, u32), cancel: &Cancel) -> Result<Picture, &'static str> {
        let (width, height) = size;
        let points = (f64::from(width) * f64::from(height)).clamp(1., MOST_POINTS);
        self.draw(points as usize, |canvas| What::Model { view, width, height, canvas }, cancel)
    }

    fn draw(&self, points: usize, what: impl Fn(Canvas) -> What, cancel: &Cancel) -> Result<Picture, &'static str> {
        let canvas = SharedMemory::new(points * 4).map_err(|_| "windows_error")?;
        match self.ask(what, Some(&canvas), &mut |_| (), cancel)? {
            Answer::Drawn { width, height } => picture(&canvas, width, height),
            _ => Err("damaged"),
        }
    }

    pub(super) fn letters(&self, page: u32, cancel: &Cancel) -> Result<Vec<Line>, &'static str> {
        let Answer::Letters(mut lines) = self.ask(|_| What::Letters { page }, None, &mut |_| (), cancel)? else {
            return Err("damaged");
        };
        lines.retain(|line| {
            let is_place = |place: &f32| (-10. ..=10.).contains(place);
            line.edges.len() == line.text.chars().count() + 1
                && line.edges.iter().chain([&line.top, &line.bottom]).all(is_place)
        });
        Ok(lines)
    }

    /// Gives each page that has `words` to `found`.
    pub(super) fn find(&self, words: &str, found: &mut dyn FnMut(Found), cancel: &Cancel) -> Result<(), &'static str> {
        let mut left = MAX_FOUND;
        let mut check = |mut one: Found| {
            one.places.truncate(left);
            left -= one.places.len();
            if !one.places.is_empty() && (one.page as usize) < MAX_PAGES {
                found(one);
            }
        };
        self.ask(|_| What::Find { words: words.into() }, None, &mut check, cancel).map(|_| ())
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        // The program closes soon by itself, so it is not started for this.
        if !self.viewer.plugin.is_running() {
            return;
        }
        let (viewer, id) = (self.viewer.clone(), self.id);
        let close = move || {
            let limit = Duration::from_secs(5);
            // If it fails, the program is gone, or drops the file when others are opened.
            let _ = viewer.plugin.call(&Question::Close(id), limit, &|| false, &mut |(): ()| ()).map(|_: Answer| ());
        };
        // Without a thread the file stays open until the program closes.
        let _ = thread::Builder::new().name("viewer close".into()).spawn(close);
    }
}

pub(super) fn picture(canvas: &SharedMemory, width: u32, height: u32) -> Result<Picture, &'static str> {
    let size = (width as usize).checked_mul(height as usize).and_then(|points| points.checked_mul(4));
    let pixels = size.filter(|size| *size > 0).and_then(|size| canvas.read(0, size));
    Ok(Picture { width, height, pixels: pixels.ok_or("damaged")? })
}

/// What was opened, when it makes sense for this kind.
fn facts(kind: Kind, answer: Answer) -> Result<Facts, &'static str> {
    match (kind, answer) {
        (Kind::Pdf | Kind::Font, Answer::Pages(pages)) => {
            let is_side = |side: f32| (0.1..=1e6).contains(&side);
            let is_good = (1..=MAX_PAGES).contains(&pages.len())
                && pages.iter().all(|(width, height)| is_side(*width) && is_side(*height));
            if is_good { Ok(Facts::Pages(pages)) } else { Err("damaged") }
        }
        (Kind::Icon, Answer::Sizes(sizes)) => {
            let is_side = |side: u32| (1..=1024).contains(&side);
            let is_good = (1..=64).contains(&sizes.len())
                && sizes.iter().all(|(width, height)| is_side(*width) && is_side(*height));
            if is_good { Ok(Facts::Sizes(sizes)) } else { Err("damaged") }
        }
        (Kind::Model, Answer::Model { triangles }) => Ok(Facts::Model { triangles }),
        (Kind::Media, Answer::Media { seconds, picture, has_sound }) => {
            let is_side = |side: u32| (1..=1 << 15).contains(&side);
            let is_good = (0. ..1e8).contains(&seconds)
                && picture.is_none_or(|(width, height)| is_side(width) && is_side(height));
            let playable = Playable { seconds, picture, has_sound };
            if is_good { Ok(Facts::Media(playable)) } else { Err("damaged") }
        }
        _ => Err("damaged"),
    }
}

/// A short fixed reason. What the program sends itself is only compared, never shown.
fn code(error: &PluginError) -> &'static str {
    const KNOWN: [&str; 14] = [
        "damaged",
        "model_not_supported",
        "needs_other_files",
        "needs_password",
        "no_media_codec",
        "no_preview",
        "not_found",
        "not_open",
        "too_large",
        "too_many_triangles",
        "too_much_memory",
        "unknown_protection",
        "windows_error",
        "wrong_password",
    ];
    match error {
        PluginError::Failed(code) => KNOWN.into_iter().find(|known| known == code).unwrap_or("damaged"),
        PluginError::Stopped => "stopped",
        // The file made it crash.
        PluginError::Broken => "damaged",
        PluginError::TooSlow => "too_slow",
        PluginError::Missing | PluginError::OtherVersion | PluginError::GaveUp => "viewer_missing",
    }
}

#[cfg(test)]
#[path = "../../tests/unit/media/viewer.rs"]
mod tests;
