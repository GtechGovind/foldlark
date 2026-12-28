//! What an item is called, and its date and size in words.

use std::time::{SystemTime, UNIX_EPOCH};

pub use backend_core::items::Kind;
use backend_core::items::{Age, Common, Disguise, Item, ItemKind, SizeStep, calendar, day_of, disguise};
use backend_engine::sizes::Total;
use gpui::{Rgba, SharedString};

use crate::ui::{
    icons,
    text::{self, decimal, t, t_with},
    theme::Colors,
};

/// How the kinds of files look.
pub trait KindLook {
    fn color(self, colors: &Colors) -> Rgba;
    /// What the badge on its icon says.
    fn letters(self) -> &'static str;
}

impl KindLook for Kind {
    fn color(self, colors: &Colors) -> Rgba {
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

    fn letters(self) -> &'static str {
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
            Self::Image => icons::PICTURE,
            // The first two are drawn as folders. Of the last nothing is known.
            Self::Folder | Self::Archive | Self::Other => "",
        }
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

/// Such as "1.9 GB". `total` is what a folder holds, when the index knows it.
pub fn size_of(item: &Item, total: Option<&Total>) -> String {
    match total {
        _ if item.kind != ItemKind::Folder => size(item.size),
        Some(total) if total.is_partial => t_with("files.size.partial", size(total.bytes)),
        Some(total) => size(total.bytes),
        None => String::new(),
    }
}

fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["files.size.kb", "files.size.mb", "files.size.gb", "files.size.tb", "files.size.pb"];
    if bytes < 1024 {
        return text::size(bytes);
    }
    let mut value = bytes as f64 / 1024.;
    let mut unit = 0;
    // 1023.5 would be written as "1024 KB".
    while value >= 1023.5 && unit + 1 < UNITS.len() {
        value /= 1024.;
        unit += 1;
    }
    t_with(UNITS[unit], decimal(value, usize::from(value < 9.95)))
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

/// Such as "18 min ago", "Yesterday" or "18 Dec". `offset` is what the user's clock adds to world time, in seconds.
pub fn date(date: Option<SystemTime>, now: SystemTime, offset: i64) -> String {
    let Some(date) = date else { return String::new() };
    let day = |time| day_of(time, offset);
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
    short_day(day(date), day(now))
}

/// Such as "2 Dec", or "2 Dec 2025" in another year.
pub fn short_day(day: i64, today: i64) -> String {
    let ((year, month, of_month), (this_year, ..)) = (calendar(day), calendar(today));
    let day = day_and_month(of_month, month);
    if year == this_year { day } else { format!("{day} {year}") }
}

/// Such as "2 Dec".
pub fn day_and_month(day: i64, month: usize) -> String {
    t_with("files.date.short", t(MONTHS[month - 1])).replacen("{day}", &day.to_string(), 1)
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
        _ => short_day(day, today),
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
pub fn clock(date: SystemTime, offset: i64) -> String {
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

/// The title of a group, such as "Last week", "Picture" or "A".
pub fn group_name(common: &Common) -> SharedString {
    let key = match common {
        Common::Age(changed) => return age(*changed),
        Common::Letter('#') => "files.group.signs",
        Common::Letter('0') => "files.group.digits",
        Common::Letter(letter) => return letter.to_string().into(),
        Common::Ending(ending) if ending.is_empty() => "files.type.none",
        Common::Ending(ending) => return t_with("files.type.other", ending).into(),
        Common::Kind(kind) => match kind {
            Kind::Folder => "files.group.folders",
            Kind::Image => "files.group.images",
            Kind::Video => "files.group.videos",
            Kind::Sound => "files.group.sounds",
            Kind::Document => "files.group.documents",
            Kind::Sheet => "files.group.sheets",
            Kind::Slides => "files.group.slides",
            Kind::Pdf => "files.type.pdf",
            Kind::Text => "files.type.text",
            Kind::Code => "files.group.code",
            Kind::Archive => "files.group.archives",
            Kind::App => "files.group.apps",
            Kind::Other => "files.type.none",
        },
        Common::Size(step) => match step {
            SizeStep::Empty => "files.group.empty",
            SizeStep::Tiny => "files.group.tiny",
            SizeStep::Small => "files.group.small",
            SizeStep::Medium => "files.group.medium",
            SizeStep::Large => "files.group.large",
            SizeStep::Huge => "files.group.huge",
        },
    };
    SharedString::new_static(t(key))
}

/// When a group was changed, such as "Last week" or "March".
fn age(age: Age) -> SharedString {
    let key = match age {
        Age::Today => "files.group.today",
        Age::Yesterday => "files.date.yesterday",
        Age::ThisWeek => "files.group.this_week",
        Age::LastWeek => "files.group.last_week",
        Age::ThisMonth => "files.group.this_month",
        Age::Month(month) => LONG_MONTHS[month - 1],
        Age::MonthOf(year, month) => return format!("{} {year}", t(LONG_MONTHS[month - 1])).into(),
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
