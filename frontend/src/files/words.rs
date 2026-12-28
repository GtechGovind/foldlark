//! What an item is called, and its date and size in words.

use std::time::{SystemTime, UNIX_EPOCH};

use backend_core::items::{Age, Disguise, Item, ItemKind, calendar, day_of, disguise};
use gpui::{Rgba, SharedString};

use crate::ui::{
    text::{t, t_with},
    theme::Colors,
};

/// The few kinds of files we draw differently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Folder,
    Document,
    Text,
    Slides,
    Image,
    Video,
    Sound,
    Code,
    Sheet,
    Pdf,
    Archive,
    /// Drawn with its Windows icon.
    /// A program, which has its own icon.
    App,
    Other,
}

const ENDINGS: [(Kind, &[&str]); 11] = [
    (Kind::App, &["exe", "msi"]),
    (Kind::Document, &["doc", "docx", "odt", "rtf"]),
    (Kind::Text, &["txt", "md", "log"]),
    (Kind::Slides, &["ppt", "pptx", "odp"]),
    (Kind::Image, &["jpg", "jpeg", "png", "gif", "webp", "svg", "bmp", "tif", "tiff", "heic", "avif", "ico"]),
    (Kind::Video, &["mp4", "mkv", "mov", "avi", "webm", "wmv", "m4v"]),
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

    pub fn color(self, colors: &Colors) -> Rgba {
        match self {
            Self::Folder => colors.accent,
            Self::Document => colors.document,
            // Dark in both themes, because the letters on it are white.
            Self::Text | Self::App | Self::Other => {
                if colors.dark {
                    colors.line
                } else {
                    colors.muted
                }
            }
            Self::Image => colors.image,
            Self::Video | Self::Sound => colors.video,
            Self::Code => colors.code,
            Self::Sheet => colors.sheet,
            Self::Pdf => colors.pdf,
            Self::Archive | Self::Slides => colors.archive,
        }
    }

    /// What the badge on its icon says.
    pub fn letters(self) -> &'static str {
        match self {
            Self::Document => "W",
            Self::Text => "TXT",
            Self::Slides => "P",
            Self::Code => "{ }",
            Self::Sheet => "X",
            Self::Pdf => "PDF",
            Self::App => "EXE",
            Self::Video => "\u{25BA}",
            Self::Sound => "\u{266A}",
            Self::Folder | Self::Image | Self::Archive | Self::Other => "",
        }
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

/// Such as "Picture" or "JSON file".
pub fn type_of(item: &Item) -> String {
    type_name(item.kind == ItemKind::Folder, item.ending())
}

/// The same for a file that is not in a list.
pub fn type_name(is_folder: bool, ending: &str) -> String {
    t(match if is_folder { Kind::Folder } else { Kind::of_ending(ending) } {
        Kind::Folder => "files.type.folder",
        Kind::Document if ending.to_ascii_lowercase().starts_with("doc") => "files.type.word",
        Kind::Text => "files.type.text",
        Kind::Slides => "files.type.slides",
        Kind::Image => "files.type.image",
        Kind::Video => "files.type.video",
        Kind::Sound => "files.type.sound",
        Kind::Sheet => "files.type.sheet",
        Kind::Pdf => "files.type.pdf",
        Kind::Archive => "files.type.archive",
        Kind::App => "files.type.app",
        _ if ending.is_empty() => "files.type.none",
        _ => return t_with("files.type.other", ending.to_uppercase()),
    })
    .into()
}

/// Such as "1.9 GB". Folders have none, because nobody added theirs up.
pub fn size_of(item: &Item) -> String {
    if item.kind == ItemKind::Folder { String::new() } else { size(item.size) }
}

fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["files.size.kb", "files.size.mb", "files.size.gb", "files.size.tb", "files.size.pb"];
    if bytes < 1024 {
        return t_with("files.size.bytes", bytes);
    }
    let mut value = bytes as f64 / 1024.;
    let mut unit = 0;
    // 1023.5 would be written as "1024 KB".
    while value >= 1023.5 && unit + 1 < UNITS.len() {
        value /= 1024.;
        unit += 1;
    }
    t_with(UNITS[unit], if value < 9.95 { format!("{value:.1}") } else { format!("{value:.0}") })
}

const MONTHS: [&str; 12] = [
    "files.month.1",
    "files.month.2",
    "files.month.3",
    "files.month.4",
    "files.month.5",
    "files.month.6",
    "files.month.7",
    "files.month.8",
    "files.month.9",
    "files.month.10",
    "files.month.11",
    "files.month.12",
];

/// Such as "18 min ago", "Yesterday" or "Dec 18". `offset` is what the user's clock adds to world time, in seconds.
pub fn date(date: Option<SystemTime>, now: SystemTime, offset: i64) -> String {
    let Some(date) = date else { return String::new() };
    let day = |time| day_of(time, offset);
    let ((year, month, of_month), (this_year, ..)) = (calendar(day(date)), calendar(day(now)));
    let days = day(now) - day(date);
    if let Ok(ago) = now.duration_since(date) {
        let minutes = ago.as_secs() / 60;
        // Hours stop at midnight, so "Yesterday" is never "20 h ago" the next morning.
        match minutes {
            0 => return t("files.date.now").into(),
            1..60 => return t_with("files.date.minutes", minutes),
            _ if days == 0 => return t_with("files.date.hours", minutes / 60),
            _ if days == 1 => return t("files.date.yesterday").into(),
            _ => {}
        }
    }
    let day = t_with("files.date.day", t(MONTHS[month - 1])).replacen("{}", &of_month.to_string(), 1);
    if year == this_year { day } else { t_with("files.date.year", day).replacen("{}", &year.to_string(), 1) }
}

/// For the column of dates: "18:22", "Yesterday", "Fri 16:20", "2 Dec" or "2 Dec 2025".
///
/// Under a title that names the day, yesterday's items say the time instead.
pub fn changed(date: Option<SystemTime>, now: SystemTime, offset: i64, has_title: bool) -> String {
    let Some(date) = date else { return String::new() };
    let (day, today) = (day_of(date, offset), day_of(now, offset));
    match today - day {
        0 => clock(date, offset),
        1 if has_title => clock(date, offset),
        1 => t("files.date.yesterday").into(),
        // The first day of 1970 was a Thursday.
        2..7 => format!("{} {}", t(WEEKDAYS[(day + 3).rem_euclid(7) as usize]), clock(date, offset)),
        _ => {
            let ((year, month, of_month), (this_year, ..)) = (calendar(day), calendar(today));
            let month = t(MONTHS[month - 1]);
            if year == this_year { format!("{of_month} {month}") } else { format!("{of_month} {month} {year}") }
        }
    }
}

/// Like [`changed`], for the Recycle Bin: "Today 16:02".
pub fn deleted(date: Option<SystemTime>, now: SystemTime, offset: i64) -> String {
    let text = changed(date, now, offset, false);
    let is_today = date.is_some_and(|date| day_of(date, offset) == day_of(now, offset));
    if is_today { format!("{} {text}", t("files.group.today")) } else { text }
}

/// Such as "2 Dec 2025, 09:15".
pub fn moment(date: SystemTime, offset: i64) -> String {
    let (year, month, day) = calendar(day_of(date, offset));
    format!("{day} {} {year}, {}", t(MONTHS[month - 1]), clock(date, offset))
}

/// The same for names of files, such as "2025-12-02 09.15", which sort by date.
pub fn moment_in_names(date: SystemTime, offset: i64) -> String {
    let (year, month, day) = calendar(day_of(date, offset));
    format!("{year}-{month:02}-{day:02} {}", clock(date, offset).replace(':', "."))
}

/// Such as "09:15".
fn clock(date: SystemTime, offset: i64) -> String {
    let seconds = match date.duration_since(UNIX_EPOCH) {
        Ok(since) => since.as_secs() as i64,
        Err(before) => -(before.duration().as_secs() as i64),
    };
    let minutes = (seconds + offset).rem_euclid(24 * 60 * 60) / 60;
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

const WEEKDAYS: [&str; 7] = [
    "files.weekday.1",
    "files.weekday.2",
    "files.weekday.3",
    "files.weekday.4",
    "files.weekday.5",
    "files.weekday.6",
    "files.weekday.7",
];

/// The title of a group, such as "Last week" or "March".
pub fn age(age: Age) -> SharedString {
    let key = match age {
        Age::Today => "files.group.today",
        Age::Yesterday => "files.date.yesterday",
        Age::ThisWeek => "files.group.this_week",
        Age::LastWeek => "files.group.last_week",
        Age::ThisMonth => "files.group.this_month",
        Age::Month(month) => LONG_MONTHS[month - 1],
        Age::Year(year) => return year.to_string().into(),
        Age::Unknown => "files.group.unknown",
    };
    SharedString::new_static(t(key))
}

/// What to say about a file whose name pretends to be another kind.
pub fn pretends(name: &str) -> Option<&'static str> {
    Some(t(match disguise(name)? {
        Disguise::Program => "properties.pretends.program",
        Disguise::TurnedLetters => "properties.pretends.turned",
    }))
}

const LONG_MONTHS: [&str; 12] = [
    "files.long_month.1",
    "files.long_month.2",
    "files.long_month.3",
    "files.long_month.4",
    "files.long_month.5",
    "files.long_month.6",
    "files.long_month.7",
    "files.long_month.8",
    "files.long_month.9",
    "files.long_month.10",
    "files.long_month.11",
    "files.long_month.12",
];

#[cfg(test)]
#[path = "../../tests/unit/files/words.rs"]
mod tests;
