//! What the app asks the viewer of risky files, and what it answers.
//!
//! Every question brings the open file along, so a viewer that ended in between makes no difference. Pictures and
//! sound travel through memory that both sides see, because they are far too large for a message.

use serde::{Deserialize, Serialize};

/// The pages of the longest document that is shown.
pub const MAX_PAGES: usize = 20_000;
/// The most places that one search finds.
pub const MAX_FOUND: usize = 5_000;
/// Sound is always sent like this: two channels of `f32`, one after the other.
pub const SOUND_RATE: u32 = 48_000;
pub const SOUND_FRAME: usize = 2 * size_of::<f32>();

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Pdf,
    /// Shown as pages too: the first one with a few lines, and then all its letters.
    Font,
    Icon,
    Model,
    /// Sound or video.
    Media,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Question {
    About {
        file: File,
        what: What,
    },
    /// The file is no longer shown.
    Close(u64),
}

#[derive(Debug, Serialize, Deserialize)]
pub struct File {
    /// The viewer keeps the file open under this number until it is closed.
    pub id: u64,
    /// A handed over file, only for reading.
    pub handle: u64,
    pub kind: Kind,
    /// The ending of its name in small letters, because some formats have no other sign.
    pub ending: String,
    pub password: Option<String>,
}

/// Handed over memory for a picture, in bytes. Its size is never less than what is asked for.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Canvas {
    pub handle: u64,
    pub size: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum What {
    /// Answered with [`Answer::Pages`], [`Answer::Sizes`], [`Answer::Model`] or [`Answer::Media`].
    Open,
    /// Draws a page, or one size of an icon.
    Page { page: u32, width: u32, canvas: Canvas },
    /// The text of a page and where it is.
    Letters { page: u32 },
    /// Each page that has `words` is a part, a [`Found`].
    Find { words: String },
    /// Draws a model.
    Model { view: View, width: u32, height: u32, canvas: Canvas },
    /// What comes next of a sound or a video, or what is at `seek` seconds. Fails with `not_open` when the
    /// viewer began anew and does not know what comes next.
    Play { seek: Option<f64>, width: u32, height: u32, canvas: Canvas },
}

/// From where a model is seen. Angles are in radians.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub around: f32,
    pub above: f32,
    /// 1 shows all of it.
    pub zoom: f32,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Answer {
    /// The size of each page.
    Pages(Vec<(f32, f32)>),
    /// The sizes in an icon, the largest first.
    Sizes(Vec<(u32, u32)>),
    Model {
        triangles: u64,
    },
    Media {
        seconds: f64,
        /// The size of the picture, the right way up. A sound has none.
        picture: Option<(u32, u32)>,
        has_sound: bool,
    },
    /// The canvas holds this many pixels, 4 bytes each: blue, green, red, alpha.
    Drawn {
        width: u32,
        height: u32,
    },
    Letters(Vec<Line>),
    Played(Played),
    Done,
}

/// Some letters beside each other. All places are parts of the page, from 0 to 1.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub text: String,
    /// Where each letter begins, and where the last one ends.
    pub edges: Vec<f32>,
    pub top: f32,
    pub bottom: f32,
}

/// The places on one page: a line, and which of its letters.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    pub page: u32,
    pub places: Vec<(u32, u32, u32)>,
}

/// The canvas begins with the picture, if there is one, and ends with the sound.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Played {
    /// When the picture is shown, in seconds, and its size.
    pub picture: Option<(f64, u32, u32)>,
    /// When the sound begins, in seconds, and its bytes.
    pub sound: Option<(f64, u32)>,
    pub is_end: bool,
}
