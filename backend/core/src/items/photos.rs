//! Photos and videos: which files they are, and the day they were taken.
//!
//! A camera writes the time on its own clock without saying where it was, so a time here is seconds since 1970
//! on that clock, not world time.

use super::{ItemKind, calendar};

/// Seconds since 1970 on the clock of the place where a photo was taken.
pub type Taken = i64;

const DAY: i64 = 24 * 60 * 60;

/// Photos, raw photos and videos, as cameras and phones write them.
const ENDINGS: [&str; 44] = [
    "3fr", "3gp", "arw", "avi", "avif", "bay", "cr2", "cr3", "crw", "dcr", "dng", "erf", "gif", "heic", "heif", "iiq",
    "jfif", "jpeg", "jpg", "k25", "kdc", "m2ts", "m4v", "mef", "mkv", "mos", "mov", "mp4", "mpg", "mrw", "mts", "nef",
    "nrw", "orf", "pef", "png", "raf", "rw2", "rwl", "sr2", "srw", "tif", "webm", "webp",
];

/// Whether a file with this name is a photo or a video.
pub fn is_photo(name: &str) -> bool {
    let (_, ending) = crate::operations::names::split_ending(name, ItemKind::File);
    let ending = ending.trim_start_matches('.').to_ascii_lowercase();
    ENDINGS.binary_search(&ending.as_str()).is_ok()
}

/// A time on a camera's clock. `None` when there is no such day, or when it is older than any digital camera:
/// one that was never set writes zeros or 1980.
pub fn taken_at(year: i64, month: i64, day: i64, hour: i64, minute: i64, second: i64) -> Option<Taken> {
    let is_time = (0..24).contains(&hour) && (0..60).contains(&minute) && (0..=60).contains(&second);
    if !is_time || !(1985..2100).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Counts from March, so the leap day comes last. `calendar` goes the other way.
    let (from_march, years) = ((month + 9) % 12, year - i64::from(month < 3));
    let days = 365 * years + years / 4 - years / 100 + years / 400 + (153 * from_march + 2) / 5 + day - 1 - 719_468;
    let (year_back, month_back, day_back) = calendar(days);
    // The 31st of April would be a day in May.
    let is_real = (year_back, month_back as i64, day_back) == (year, month, day);
    is_real.then_some(days * DAY + hour * 60 * 60 + minute * 60 + second)
}

/// The day in a name such as `IMG_20240102_101112.jpg`, `IMG-20240102-WA0001.jpg`, `Screenshot 2024-01-02 101112.png`
/// or the folder `2024-01-02`.
pub fn taken_in_name(name: &str) -> Option<Taken> {
    let numbers: Vec<&str> =
        name.split(|letter: char| !letter.is_ascii_digit()).filter(|part| !part.is_empty()).collect();
    (0..numbers.len()).find_map(|at| {
        // The numbers that belong together, without what stands between them.
        let (day, rest) = match numbers[at..] {
            [year, month, day, ..] if (year.len(), month.len(), day.len()) == (4, 2, 2) => {
                (format!("{year}{month}{day}"), at + 3)
            }
            [one, ..] if one.len() == 8 => (one.to_owned(), at + 1),
            // Date and time in one, with or without parts of a second.
            [one, ..] if matches!(one.len(), 14 | 17) => return read_day(&one[..8], &one[8..14]),
            _ => return None,
        };
        let time = match numbers[rest..] {
            [hour, minute, second, ..] if [hour, minute, second].iter().all(|part| part.len() == 2) => {
                format!("{hour}{minute}{second}")
            }
            [one, ..] if matches!(one.len(), 6 | 9) => one[..6].to_owned(),
            _ => String::new(),
        };
        read_day(&day, &time).or_else(|| read_day(&day, ""))
    })
}

/// Reads `20240102` and `101112`. Without a time it is the start of the day.
fn read_day(day: &str, time: &str) -> Option<Taken> {
    let part = |text: &str, from: usize, to: usize| text.get(from..to).map_or(Some(0), |part| part.parse().ok());
    taken_at(
        part(day, 0, 4)?,
        part(day, 4, 6)?,
        part(day, 6, 8)?,
        part(time, 0, 2)?,
        part(time, 2, 4)?,
        part(time, 4, 6)?,
    )
}

/// The folders a photo goes to: its year, and in it its day, such as `2024` and `2024-01-02`. The day comes first
/// in no country this way, but then the folders sort by themselves.
pub fn day_folders(taken: Taken) -> [String; 2] {
    let (year, month, day) = calendar(taken.div_euclid(DAY));
    [year.to_string(), format!("{year}-{month:02}-{day:02}")]
}

#[cfg(test)]
#[path = "../../tests/unit/items/photos.rs"]
mod tests;
