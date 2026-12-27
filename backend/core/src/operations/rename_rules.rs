//! Makes new names from old ones, step by step: replace text, add numbers, dates or photo details, change capitals.

use std::{borrow::Cow, time::SystemTime};

use regex::{NoExpand, Regex, RegexBuilder};
use serde::{Deserialize, Serialize};

use super::names::split_ending;
use crate::items::{ItemKind, calendar, day_of};

/// A set of steps with a name, to use again.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RenamePreset {
    pub name: String,
    pub rules: RenameRules,
}

/// All steps, done one after the other.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RenameRules {
    pub steps: Vec<RenameStep>,
    /// Change the ending of files too, such as ".jpg".
    pub with_ending: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum RenameStep {
    Replace {
        find: String,
        with: String,
        /// `find` is a regex, and `with` may use its groups as `$1`.
        regex: bool,
        match_case: bool,
    },
    Text {
        text: String,
        place: Put,
    },
    Number {
        start: u32,
        step: u32,
        /// Filled up with zeros to this length.
        digits: u8,
        place: Put,
    },
    Date {
        date: WhichDate,
        style: DateStyle,
        place: Put,
    },
    Photo {
        detail: PhotoDetail,
        place: Put,
    },
    Capitals {
        style: Capitals,
    },
}

/// Where something new goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Put {
    Start,
    #[default]
    End,
    /// In place of the old name.
    Whole,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WhichDate {
    #[default]
    Changed,
    /// When the camera took the picture.
    Taken,
}

/// All of them sort by time when they are sorted by name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DateStyle {
    /// 2026-03-12
    #[default]
    Day,
    /// 2026-03-12 14.05.09
    Second,
    /// 2026-03
    Month,
    /// 2026
    Year,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhotoDetail {
    #[default]
    Camera,
    /// Such as "4000x3000".
    Size,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capitals {
    #[default]
    Small,
    Large,
    /// Only the first letter of the name.
    First,
    /// The first letter of every word.
    Words,
}

/// What the steps may need to know about an item.
#[derive(Clone, Debug)]
pub struct Subject<'a> {
    pub name: &'a str,
    pub kind: ItemKind,
    pub changed: Option<SystemTime>,
    pub photo: Option<&'a Photo>,
}

/// What a picture says about itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Photo {
    pub taken: Option<SystemTime>,
    pub camera: Option<String>,
    pub width: u32,
    pub height: u32,
}

/// The find text of this step is no regex, or not a finished one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BadRegex(pub usize);

/// Steps that are ready for any number of names.
pub struct Renamer<'a> {
    rules: &'a RenameRules,
    /// One for each step. `None` for steps that look for nothing.
    finds: Vec<Option<(Regex, Cow<'a, str>)>>,
    /// Seconds to add to world time for the user's clock at that time.
    clock: &'a (dyn Fn(SystemTime) -> i64 + Sync),
}

/// A regex that needs more memory than this would also be too slow while typing.
const LARGEST_REGEX: usize = 1024 * 1024;

impl RenameRules {
    /// Whether any step uses what is written inside pictures. Reading that takes a while.
    pub fn needs_photos(&self) -> bool {
        self.steps
            .iter()
            .any(|step| matches!(step, RenameStep::Photo { .. } | RenameStep::Date { date: WhichDate::Taken, .. }))
    }
}

impl<'a> Renamer<'a> {
    pub fn new(rules: &'a RenameRules, clock: &'a (dyn Fn(SystemTime) -> i64 + Sync)) -> Result<Self, BadRegex> {
        let find = |(at, step): (usize, &'a RenameStep)| match step {
            RenameStep::Replace { find, with, regex, match_case } if !find.is_empty() => {
                let pattern = if *regex { Cow::Borrowed(find.as_str()) } else { regex::escape(find).into() };
                let built = RegexBuilder::new(&pattern).case_insensitive(!match_case).size_limit(LARGEST_REGEX).build();
                let with = if *regex { clear_groups(with) } else { Cow::Borrowed(with.as_str()) };
                built.map(|built| Some((built, with))).map_err(|_| BadRegex(at))
            }
            _ => Ok(None),
        };
        let finds = rules.steps.iter().enumerate().map(find).collect::<Result<_, _>>()?;
        Ok(Self { rules, finds, clock })
    }

    /// The new name of the item that is number `at` in the list, from zero.
    ///
    /// `None` when it has no such date or photo detail. Then it is better left alone.
    pub fn name(&self, item: &Subject, at: usize) -> Option<String> {
        let (start, ending) = if self.rules.with_ending { (item.name, "") } else { split_ending(item.name, item.kind) };
        let mut name = start.to_owned();
        for (step, find) in self.rules.steps.iter().zip(&self.finds) {
            let (new, place) = match step {
                RenameStep::Replace { regex, .. } => {
                    if let Some((find, with)) = find {
                        let new = if *regex {
                            find.replace_all(&name, with.as_ref())
                        } else {
                            find.replace_all(&name, NoExpand(with))
                        };
                        if let Cow::Owned(new) = new {
                            name = new;
                        }
                    }
                    continue;
                }
                RenameStep::Capitals { style } => {
                    name = capitals(&name, *style);
                    continue;
                }
                RenameStep::Text { text, place } => (text.clone(), place),
                RenameStep::Number { start, step, digits, place } => {
                    let number = u64::from(*start) + at as u64 * u64::from(*step);
                    (format!("{number:0width$}", width = usize::from(*digits)), place)
                }
                RenameStep::Date { date, style, place } => {
                    let time = match date {
                        WhichDate::Changed => item.changed,
                        WhichDate::Taken => item.photo?.taken,
                    };
                    (date_text(time?, *style, (self.clock)(time?)), place)
                }
                RenameStep::Photo { detail, place } => (photo_text(item.photo?, *detail)?, place),
            };
            match place {
                Put::Start => name.insert_str(0, &new),
                Put::End => name.push_str(&new),
                Put::Whole => name = new,
            }
        }
        name.push_str(ending);
        Some(name)
    }
}

/// `$1x` would mean a group called "1x". People mean group 1 and then an x.
fn clear_groups(with: &str) -> Cow<'_, str> {
    let mut text = String::with_capacity(with.len());
    let mut rest = with;
    while let Some(at) = rest.find('$') {
        let (before, after) = rest.split_at(at);
        text.push_str(before);
        let after = &after[1..];
        if let Some(after) = after.strip_prefix('$') {
            text.push_str("$$");
            rest = after;
            continue;
        }
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            text.push('$');
        } else {
            text.push_str(&format!("${{{}}}", &after[..digits]));
        }
        rest = &after[digits..];
    }
    text.push_str(rest);
    text.into()
}

fn capitals(name: &str, style: Capitals) -> String {
    match style {
        Capitals::Small => return name.to_lowercase(),
        Capitals::Large => return name.to_uppercase(),
        Capitals::First | Capitals::Words => {}
    }
    let mut text = String::with_capacity(name.len());
    let mut is_next = true;
    for letter in name.chars() {
        if !letter.is_alphanumeric() {
            // "don't" is one word.
            is_next |= style == Capitals::Words && !matches!(letter, '\'' | '’');
            text.push(letter);
        } else if std::mem::take(&mut is_next) {
            text.extend(letter.to_uppercase());
        } else {
            text.extend(letter.to_lowercase());
        }
    }
    text
}

fn date_text(time: SystemTime, style: DateStyle, clock: i64) -> String {
    let (year, month, day) = calendar(day_of(time, clock));
    match style {
        DateStyle::Year => format!("{year:04}"),
        DateStyle::Month => format!("{year:04}-{month:02}"),
        DateStyle::Day => format!("{year:04}-{month:02}-{day:02}"),
        DateStyle::Second => {
            let seconds = match time.duration_since(SystemTime::UNIX_EPOCH) {
                Ok(since) => since.as_secs() as i64,
                Err(before) => -(before.duration().as_secs() as i64),
            };
            let second = (seconds + clock).rem_euclid(24 * 60 * 60);
            // A colon is not allowed in a name.
            let (hour, minute, second) = (second / 3600, second / 60 % 60, second % 60);
            format!("{year:04}-{month:02}-{day:02} {hour:02}.{minute:02}.{second:02}")
        }
    }
}

fn photo_text(photo: &Photo, detail: PhotoDetail) -> Option<String> {
    match detail {
        PhotoDetail::Size => (photo.width > 0).then(|| format!("{}x{}", photo.width, photo.height)),
        PhotoDetail::Camera => {
            let camera = photo.camera.as_deref()?.trim();
            let clean = |letter: char| if letter < ' ' || r#"<>:"/\|?*"#.contains(letter) { '-' } else { letter };
            (!camera.is_empty()).then(|| camera.chars().map(clean).collect())
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/operations/rename_rules.rs"]
mod tests;
