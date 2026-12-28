//! What else was typed besides names, such as `type:photo changed:week size:>10mb artist:abba`.

const DAY: u32 = 86_400;

/// Kinds of files that belong together, by the ending of their names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Media {
    Photo,
    Music,
    Video,
    Document,
}

const ENDINGS: [(Media, &[&str]); 4] = [
    (
        Media::Photo,
        &["jpg", "jpeg", "png", "gif", "webp", "bmp", "tif", "tiff", "heic", "avif", "dng", "cr2", "nef", "arw"],
    ),
    (Media::Music, &["mp3", "wav", "flac", "ogg", "m4a", "aac", "wma", "opus"]),
    (Media::Video, &["mp4", "mkv", "mov", "avi", "webm", "wmv", "m4v"]),
    (
        Media::Document,
        &[
            "pdf", "doc", "docx", "docm", "xls", "xlsx", "xlsm", "ppt", "pptx", "pptm", "odt", "ods", "odp", "rtf",
            "txt", "md",
        ],
    ),
];

impl Media {
    /// The kind of a file with this name.
    pub fn of(name: &str) -> Option<Self> {
        let ending = name.rsplit_once('.')?.1;
        let has = |endings: &[&str]| endings.iter().any(|own| own.eq_ignore_ascii_case(ending));
        ENDINGS.iter().find(|(_, endings)| has(endings)).map(|(media, _)| *media)
    }
}

/// The one kind of thing to look for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanted {
    Files,
    Folders,
    Apps,
    /// Pages of Windows Settings.
    Pages,
    Media(Media),
    /// Files with this ending, in small letters.
    Ending(String),
}

/// Something a photo, a song or a document says about itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Detail {
    Title,
    Artist,
    Album,
    Genre,
    Author,
    Camera,
    /// The day of a photo, as 2024-05-31.
    Taken,
}

impl Detail {
    pub const ALL: [Self; 7] =
        [Self::Title, Self::Artist, Self::Album, Self::Genre, Self::Author, Self::Camera, Self::Taken];

    /// What is typed for it, before a colon.
    pub fn key(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Artist => "artist",
            Self::Album => "album",
            Self::Genre => "genre",
            Self::Author => "author",
            Self::Camera => "camera",
            Self::Taken => "taken",
        }
    }
}

/// Kind, size and date. Nothing set lets everything through.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    pub wanted: Option<Wanted>,
    /// Bytes.
    more_than: Option<u64>,
    less_than: Option<u64>,
    /// Changed at most this many seconds ago.
    within: Option<u32>,
}

impl Filter {
    /// Uses `key:value`. False when the key is none of ours. A value that makes no sense yet changes nothing.
    pub fn take(&mut self, key: &str, value: &str) -> bool {
        match key {
            "type" => self.wanted = wanted(value).or(self.wanted.take()),
            "changed" => self.within = within(value).or(self.within),
            "size" => match (value.strip_prefix('>').and_then(bytes), value.strip_prefix('<').and_then(bytes)) {
                (Some(size), _) => self.more_than = Some(size),
                (_, Some(size)) => self.less_than = Some(size),
                _ => {}
            },
            _ => return false,
        }
        true
    }

    /// Whether a file or folder may be shown. `name` is in small letters, and the times are seconds since 1970.
    pub fn fits(&self, name: &[u8], is_folder: bool, size: u64, modified: u32, now: u32) -> bool {
        let has_ending = |own: &str| name.strip_suffix(own.as_bytes()).is_some_and(|name| name.ends_with(b"."));
        let is_wanted = match &self.wanted {
            None => true,
            Some(Wanted::Folders) => is_folder,
            Some(Wanted::Files) => !is_folder,
            Some(Wanted::Apps | Wanted::Pages) => false,
            Some(Wanted::Ending(ending)) => !is_folder && has_ending(ending),
            Some(Wanted::Media(media)) => {
                let endings = ENDINGS.iter().filter(|(own, _)| own == media).flat_map(|(_, endings)| *endings);
                !is_folder && endings.into_iter().any(|ending| has_ending(ending))
            }
        };
        let has_size = self.more_than.is_some() || self.less_than.is_some();
        is_wanted
            && !(has_size && is_folder)
            && self.more_than.is_none_or(|least| size > least)
            && self.less_than.is_none_or(|most| size < most)
            && self.within.is_none_or(|within| now.saturating_sub(modified) <= within)
    }
}

fn wanted(value: &str) -> Option<Wanted> {
    Some(match value {
        "file" => Wanted::Files,
        "folder" => Wanted::Folders,
        "app" => Wanted::Apps,
        "setting" => Wanted::Pages,
        "photo" => Wanted::Media(Media::Photo),
        "music" => Wanted::Media(Media::Music),
        "video" => Wanted::Media(Media::Video),
        "document" => Wanted::Media(Media::Document),
        other => Wanted::Ending(Some(other.trim_start_matches('.')).filter(|ending| !ending.is_empty())?.into()),
    })
}

fn within(value: &str) -> Option<u32> {
    match value {
        "day" | "today" => Some(DAY),
        "week" => Some(7 * DAY),
        "month" => Some(30 * DAY),
        "year" => Some(365 * DAY),
        _ => None,
    }
}

/// From "10mb" to bytes.
fn bytes(value: &str) -> Option<u64> {
    let digits = value.find(|letter: char| !letter.is_ascii_digit()).unwrap_or(value.len());
    let steps = match &value[digits..] {
        "" | "b" => 0,
        "kb" => 1,
        "mb" => 2,
        "gb" => 3,
        "tb" => 4,
        _ => return None,
    };
    value[..digits].parse::<u64>().ok()?.checked_mul(1 << (10 * steps))
}

#[cfg(test)]
#[path = "../../tests/unit/search/filter.rs"]
mod tests;
