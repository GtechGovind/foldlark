//! Reads what a server says about the items of a folder.

use std::time::{Duration, SystemTime};

use backend_core::{items::ItemKind, navigation::to_name};
use plugin_api::remote::Entry;

use crate::time::{Date, seconds, year_of};

/// A line of a modern list, such as "type=file;size=12;modify=20240102030405; a name".
pub fn fact_line(line: &[u8]) -> Option<Entry> {
    let space = line.iter().position(|byte| *byte == b' ')?;
    let facts = String::from_utf8_lossy(&line[..space]).to_lowercase();
    let fact = |name: &str| facts.split(';').find_map(|fact| fact.strip_prefix(name)?.strip_prefix('='));
    let kind = fact("type")?;
    if kind == "cdir" || kind == "pdir" {
        return None;
    }
    let modified = fact("modify").and_then(|date| {
        let part = |from: usize, to: usize| date.get(from..to)?.parse::<u32>().ok();
        let day = Date { year: part(0, 4)?, month: part(4, 6)?, day: part(6, 8)? };
        seconds(day, part(8, 10)?, part(10, 12)?, part(12, 14)?)
    });
    let mode = fact("unix.mode").and_then(|mode| u32::from_str_radix(mode, 8).ok());
    let entry = Entry {
        name: name(&line[space + 1..])?,
        kind: if kind == "dir" { ItemKind::Folder } else { ItemKind::File },
        size: fact("size").and_then(|size| size.parse().ok()).unwrap_or_default(),
        modified: modified.map(at),
        is_link: kind.contains("link"),
        mode,
    };
    Some(entry)
}

/// A line of the old lists, which were made for people. `now` helps with dates that have no year.
pub fn old_line(line: &[u8], now: u64) -> Option<Entry> {
    if line.first()?.is_ascii_digit() { dos_line(line) } else { unix_line(line, now) }
}

/// Such as "-rw-r--r--   1 owner group   1234 Jan  2 03:04 a name".
fn unix_line(line: &[u8], now: u64) -> Option<Entry> {
    let mut words = Words(line);
    let rights = words.next()?;
    let kind = *rights.first()?;
    if !matches!(kind, b'-' | b'd' | b'l') || rights.len() < 10 {
        return None;
    }
    let mut before: Vec<&str> = Vec::new();
    // Some servers leave out the group, so the month says where the date begins.
    let month = loop {
        let word = std::str::from_utf8(words.next()?).ok()?;
        match MONTHS.iter().position(|month| month.eq_ignore_ascii_case(word)) {
            Some(month) if before.len() >= 2 => break month as u32 + 1,
            _ => before.push(word),
        }
        if before.len() > 6 {
            return None;
        }
    };
    let size = before.last()?.parse().unwrap_or_default();
    let text = |word| std::str::from_utf8(word).ok();
    let day = text(words.next()?)?.parse().ok()?;
    let year_or_time = text(words.next()?)?;
    let modified = match year_or_time.split_once(':') {
        Some((hour, minute)) => {
            let (hour, minute) = (hour.parse().ok()?, minute.parse().ok()?);
            let of = |year| seconds(Date { year, month, day }, hour, minute, 0);
            // Without a year it is from the last twelve months. A day more, because clocks differ.
            let this = of(year_of(now))?;
            if this > now + 24 * 60 * 60 { of(year_of(now) - 1) } else { Some(this) }
        }
        None => seconds(Date { year: year_or_time.parse().ok()?, month, day }, 0, 0, 0),
    };
    let mut rest = words.0.get(1..)?;
    if kind == b'l'
        && let Some(arrow) = rest.windows(4).position(|part| part == b" -> ")
    {
        rest = &rest[..arrow];
    }
    let bits =
        rights[1..10].iter().fold(0, |mode, letter| mode << 1 | u32::from(!matches!(letter, b'-' | b'S' | b'T')));
    let kind = (if kind == b'd' { ItemKind::Folder } else { ItemKind::File }, kind == b'l');
    Some(Entry {
        name: name(rest)?,
        kind: kind.0,
        size: if kind.0 == ItemKind::Folder { 0 } else { size },
        modified: modified.map(at),
        is_link: kind.1,
        mode: Some(bits),
    })
}

/// Such as "01-02-24  03:04PM       <DIR>          a name".
fn dos_line(line: &[u8]) -> Option<Entry> {
    let mut words = Words(line);
    let mut word = || std::str::from_utf8(words.next()?).ok();
    let (date, time, size) = (word()?, word()?, word()?);
    let mut parts = date.split(['-', '/']).filter_map(|part| part.parse::<u32>().ok());
    let (month, day, year) = (parts.next()?, parts.next()?, parts.next()?);
    let year = if year < 70 {
        year + 2000
    } else if year < 100 {
        year + 1900
    } else {
        year
    };
    let (hour, minute) = time.split_once(':')?;
    let hour: u32 = hour.parse().ok()?;
    let hour = match minute.get(2..).map(str::to_ascii_lowercase).as_deref() {
        Some("pm") => hour % 12 + 12,
        Some("am") => hour % 12,
        _ => hour,
    };
    let modified = seconds(Date { year, month, day }, hour, minute.get(..2)?.parse().ok()?, 0);
    let is_folder = size.eq_ignore_ascii_case("<dir>");
    let start = words.0.iter().position(|byte| *byte != b' ')?;
    Some(Entry {
        name: name(&words.0[start..])?,
        kind: if is_folder { ItemKind::Folder } else { ItemKind::File },
        size: size.parse().unwrap_or_default(),
        modified: modified.map(at),
        is_link: false,
        mode: None,
    })
}

const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

/// Splits at any number of spaces, and keeps the rest as it is.
struct Words<'a>(&'a [u8]);

impl<'a> Iterator for Words<'a> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<&'a [u8]> {
        let start = self.0.iter().position(|byte| *byte != b' ')?;
        let rest = &self.0[start..];
        let end = rest.iter().position(|byte| *byte == b' ').unwrap_or(rest.len());
        self.0 = &rest[end..];
        Some(&rest[..end])
    }
}

/// `None` for names that would lead somewhere else.
fn name(bytes: &[u8]) -> Option<String> {
    // Some servers give the whole path.
    let name = bytes.rsplit(|byte| *byte == b'/').next()?;
    (!matches!(name, b"" | b"." | b"..")).then(|| to_name(name))
}

fn at(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
}

#[cfg(test)]
#[path = "../../tests/unit/ftp/listing.rs"]
mod tests;
