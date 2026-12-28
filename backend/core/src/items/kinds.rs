//! What sort of file something is, told by its ending. The look, groups and rules all use these few.

use super::{Item, ItemKind};
use serde::{Deserialize, Serialize};

/// The few kinds of files that differ for the user, in the order of their groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Folder,
    Image,
    Video,
    Sound,
    Document,
    Sheet,
    Slides,
    Pdf,
    Text,
    Code,
    Archive,
    /// A program, which has its own icon.
    App,
    /// Drawn with its Windows icon.
    Other,
}

const ENDINGS: [(Kind, &[&str]); 12] = [
    (Kind::App, &["exe", "msi"]),
    (Kind::Document, &["doc", "docx", "odt", "rtf"]),
    (Kind::Text, &["txt", "md", "log"]),
    (Kind::Slides, &["ppt", "pptx", "odp"]),
    (Kind::Image, &["jpg", "jpeg", "png", "gif", "webp", "svg", "bmp", "tif", "tiff", "heic", "avif", "ico"]),
    (Kind::Image, &["heif", "jfif", "arw", "cr2", "cr3", "dng", "nef", "orf", "pef", "raf", "rw2", "srw"]),
    (Kind::Video, &["mp4", "mkv", "mov", "avi", "webm", "wmv", "m4v", "3gp", "mpg", "mts", "m2ts"]),
    (Kind::Sound, &["mp3", "wav", "flac", "ogg", "m4a", "aac", "wma"]),
    (
        Kind::Code,
        &["rs", "js", "ts", "json", "html", "css", "py", "c", "cpp", "h", "cs", "java", "toml", "yaml", "yml", "xml"],
    ),
    (Kind::Sheet, &["xls", "xlsx", "ods", "csv"]),
    (Kind::Pdf, &["pdf"]),
    (
        Kind::Archive,
        &[
            "zip", "7z", "rar", "tar", "gz", "tgz", "bz2", "tbz2", "tbz", "xz", "txz", "zst", "tzst", "cab", "iso",
            "lzh", "lha", "lz4", "lzma", "z",
        ],
    ),
];

impl Kind {
    pub fn of(item: &Item) -> Self {
        if item.kind == ItemKind::Folder { Self::Folder } else { Self::of_ending(item.ending()) }
    }

    pub fn of_ending(ending: &str) -> Self {
        let is_ours = |endings: &&(Kind, &[&str])| endings.1.iter().any(|own| own.eq_ignore_ascii_case(ending));
        ENDINGS.iter().find(is_ours).map_or(Self::Other, |(kind, _)| *kind)
    }

    /// Whether the list shows what is inside instead of an icon.
    pub fn is_picture(self) -> bool {
        matches!(self, Self::Image | Self::Video)
    }

    /// Whether Windows may have a small picture of what is inside.
    pub fn has_thumbnail(self) -> bool {
        !matches!(self, Self::Folder | Self::Code | Self::Archive | Self::Other)
    }
}
