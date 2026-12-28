//! What a crash leaves behind. A report holds only text of our own source code and numbers, never a file name.

use std::{
    fmt, fs, io,
    path::{Path, PathBuf},
};

use super::{events, send, time};

/// Written while the app ends. It gets its date at the next start.
pub const NEW: &str = "crash.new";
/// How many reports stay.
const KEEP: usize = 5;

/// Messages of Rust itself that hold only numbers.
const WHOLE: [&str; 5] = [
    "index out of bounds: the len is ",
    "range start index ",
    "range end index ",
    "slice index starts at ",
    "mid > len",
];
/// After these comes a value, which could be anything.
const BEGINNINGS: [&str; 5] = [
    "called `Result::unwrap()` on an `Err` value",
    "called `Result::unwrap_err()` on an `Ok` value",
    "already borrowed",
    "already mutably borrowed",
    "byte index",
];
const LEFT_OUT: &str = "(left out, it may hold a name)";

pub struct Crash<'a> {
    pub version: &'static str,
    pub cause: Cause<'a>,
    /// Places in our program, the newest first. `None` is in a part of Windows or another program.
    pub stack: &'a [Option<usize>],
}

pub enum Cause<'a> {
    Panic {
        /// Already made safe by [`fixed`] or [`made`].
        message: Safe<'a>,
        file: &'a str,
        line: u32,
    },
    /// Windows ended the program, with the number Windows has for the reason.
    Windows { code: u32 },
}

/// A message without anything of the user in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Safe<'a>(&'a str);

/// A message that is written like this in the source code.
pub fn fixed(message: &'static str) -> Safe<'static> {
    Safe(message)
}

/// A message that was put together while the app ran, so it may hold a file name. Only what is known stays.
pub fn made(message: &str) -> Safe<'_> {
    let has_only_numbers = WHOLE.iter().any(|start| message.starts_with(start))
        && message.chars().all(|letter| letter.is_ascii_alphanumeric() || " :.,<>()`".contains(letter))
        && message.len() < 120;
    if has_only_numbers {
        return Safe(message);
    }
    Safe(BEGINNINGS.iter().find(|start| message.starts_with(**start)).unwrap_or(&LEFT_OUT))
}

/// Writes without asking for memory, because there may be none.
impl fmt::Display for Crash<'_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(out, "version: {}", self.version)?;
        match &self.cause {
            Cause::Panic { message, file, line } => {
                writeln!(out, "message: {}\nplace: {}:{line}", message.0, in_source(file))?;
            }
            Cause::Windows { code } => writeln!(out, "code: 0x{code:08X}")?,
        }
        for place in self.stack {
            match place {
                Some(place) => writeln!(out, "at: Undofold+0x{place:X}")?,
                None => writeln!(out, "at: outside")?,
            }
        }
        Ok(())
    }
}

/// The path of a source file, without the folders of the PC that built the app.
fn in_source(file: &str) -> &str {
    let is_whole = file.starts_with(['/', '\\']) || file.as_bytes().get(1) == Some(&b':');
    if !is_whole {
        return file;
    }
    // Such as "gpui-0.3.0\src\window.rs": from the folder before the last "src".
    let source = file.rfind("\\src\\").or_else(|| file.rfind("/src/")).unwrap_or(file.len());
    let before = file[..source].rfind(['\\', '/']);
    let name = file.rfind(['\\', '/']);
    before.or(name).map_or(file, |at| &file[at + 1..])
}

/// Gives a report of the last run its date, and logs that there was one. Older reports than the newest few go.
pub fn found(folder: &Path) -> io::Result<bool> {
    let new = folder.join(NEW);
    let when = match fs::metadata(&new) {
        Ok(details) => details.modified()?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    let mut name = String::from("crash-");
    time::write_utc(when, &mut name);
    fs::rename(&new, folder.join(name.replace(':', "-") + ".txt"))?;
    let reports = reports(folder)?;
    for old in reports.iter().rev().skip(KEEP) {
        // It goes at the next crash.
        let _ = fs::remove_file(old);
    }
    send(super::Line { level: "error", event: events::APP_CRASH_FOUND, ..super::Line::new() });
    Ok(true)
}

/// The reports that are there, the oldest first.
pub fn reports(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let is_report = |path: &PathBuf| {
        let name = path.file_name().map(|name| name.to_string_lossy());
        name.is_some_and(|name| name.starts_with("crash-") && name.ends_with(".txt"))
    };
    let files = fs::read_dir(folder)?.map(|file| Ok(file?.path())).collect::<io::Result<Vec<_>>>()?;
    let mut reports: Vec<_> = files.into_iter().filter(is_report).collect();
    // The date is in the name.
    reports.sort();
    Ok(reports)
}

#[cfg(test)]
#[path = "../../tests/unit/logs/crash.rs"]
mod tests;
