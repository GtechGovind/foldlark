//! What an item is called, and its date and size in words.

use std::time::SystemTime;

use backend_core::items::{Age, Item, ItemKind, calendar, day_of};
use gpui::Rgba;

use crate::ui::{
    text::{t, t_with},
    theme::Colors,
};

/// The few kinds of files we draw differently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Folder,
    Document,
    Image,
    Video,
    Sound,
    Code,
    Sheet,
    Pdf,
    Archive,
    /// Drawn with its Windows icon.
    Other,
}

const ENDINGS: [(Kind, &[&str]); 8] = [
    (Kind::Document, &["doc", "docx", "odt", "rtf", "txt", "md", "ppt", "pptx", "odp"]),
    (Kind::Image, &["jpg", "jpeg", "png", "gif", "webp", "svg", "bmp", "tif", "tiff", "heic", "avif", "ico"]),
    (Kind::Video, &["mp4", "mkv", "mov", "avi", "webm", "wmv", "m4v"]),
    (Kind::Sound, &["mp3", "wav", "flac", "ogg", "m4a", "aac", "wma"]),
    (
        Kind::Code,
        &["rs", "js", "ts", "json", "html", "css", "py", "c", "cpp", "h", "cs", "java", "toml", "yaml", "yml", "xml"],
    ),
    (Kind::Sheet, &["xls", "xlsx", "ods", "csv"]),
    (Kind::Pdf, &["pdf"]),
    (Kind::Archive, &["zip", "7z", "rar", "tar", "gz", "xz", "zst"]),
];

impl Kind {
    pub fn of(item: &Item) -> Self {
        if item.kind == ItemKind::Folder {
            return Self::Folder;
        }
        let ending = item.ending();
        let is_ours = |endings: &&(Kind, &[&str])| endings.1.iter().any(|own| own.eq_ignore_ascii_case(ending));
        ENDINGS.iter().find(is_ours).map_or(Self::Other, |(kind, _)| *kind)
    }

    pub fn color(self, colors: &Colors) -> Rgba {
        match self {
            Self::Folder => colors.accent,
            Self::Document => colors.document,
            Self::Image => colors.image,
            Self::Video | Self::Sound => colors.video,
            Self::Code => colors.code,
            Self::Sheet => colors.sheet,
            Self::Pdf => colors.pdf,
            Self::Archive => colors.archive,
            Self::Other => colors.muted,
        }
    }

    /// Whether Windows may have a small picture of what is inside.
    pub fn has_thumbnail(self) -> bool {
        !matches!(self, Self::Folder | Self::Code | Self::Archive | Self::Other)
    }
}

/// Such as "JPG image".
pub fn type_of(item: &Item) -> String {
    let kind = match Kind::of(item) {
        Kind::Folder => return t("files.type.folder").into(),
        Kind::Document => "files.type.document",
        Kind::Image => "files.type.image",
        Kind::Video => "files.type.video",
        Kind::Sound => "files.type.sound",
        Kind::Code => "files.type.code",
        Kind::Sheet => "files.type.sheet",
        Kind::Pdf => "files.type.pdf",
        Kind::Archive => "files.type.archive",
        Kind::Other if item.ending().is_empty() => return t("files.type.none").into(),
        Kind::Other => "files.type.other",
    };
    t_with(kind, item.ending().to_uppercase())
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

/// The title of a group, such as "Last week" or "March".
pub fn age(age: Age) -> String {
    let key = match age {
        Age::Today => "files.group.today",
        Age::Yesterday => "files.date.yesterday",
        Age::ThisWeek => "files.group.this_week",
        Age::LastWeek => "files.group.last_week",
        Age::ThisMonth => "files.group.this_month",
        Age::Month(month) => LONG_MONTHS[month - 1],
        Age::Year(year) => return year.to_string(),
        Age::Unknown => "files.group.unknown",
    };
    t(key).into()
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
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn sizes_are_short() {
        let cases = [(0, "0 bytes"), (1023, "1023 bytes"), (1536, "1.5 KB"), (18 * 1024, "18 KB")];
        for (bytes, text) in cases {
            assert_eq!(size(bytes), text);
        }
        assert_eq!(size(1024 * 1024 - 1), "1.0 MB");
        assert_eq!(size(u64::MAX), "16384 PB");
    }

    #[test]
    fn dates_are_as_people_say_them() {
        // Dec 27 2026, 14:00.
        let now = UNIX_EPOCH + Duration::from_secs(1_798_380_000);
        let ago = |hours: u64| date(Some(now - Duration::from_secs(hours * 3600)), now, 0);
        assert_eq!(date(Some(now), now, 0), "Just now");
        assert_eq!(date(Some(now - Duration::from_secs(18 * 60)), now, 0), "18 min ago");
        assert_eq!((ago(5), ago(15), ago(39)), ("5 h ago".into(), "Yesterday".into(), "Dec 25".into()));
        assert_eq!(ago(24 * 365), "Dec 27, 2025");
        // Someone 12 hours ahead is already in the next day.
        assert_eq!(date(Some(now - Duration::from_secs(5 * 3600)), now, 12 * 3600), "Yesterday");
        assert_eq!(date(Some(now + Duration::from_secs(48 * 3600)), now, 0), "Dec 29");
        assert_eq!(date(None, now, 0), "");
    }
}
