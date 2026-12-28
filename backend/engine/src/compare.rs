//! Compares two folders, or two texts.

use std::{
    io,
    path::Path,
    time::{Duration, Instant},
};

use backend_core::{
    items::ItemPath,
    logs::{Job, events},
    operations::compare::{By, Pair, pairs, without_inner},
    preview::{Beside, TextFile, side_by_side},
};
use backend_system::media::PreviewFile;

use crate::{Cancel, Events, Running, operations::is_identical, trees};

const TELL_EVERY: Duration = Duration::from_millis(100);
/// Texts above this size are not for reading side by side.
const LARGEST_TEXT: u64 = 8 << 20;
/// Lines read at once.
const LINES: usize = 10_000;

/// Finds differences between folders and between texts.
#[derive(Clone, Copy)]
pub struct Compare;

/// What comparing two folders tells the page.
#[derive(Clone, Debug, PartialEq)]
pub enum Comparing {
    /// Files and folders seen so far.
    Looking(u64),
    /// Bytes compared, and all that have to be.
    Reading { done: u64, total: u64 },
    /// Always the last one, unless it was cancelled.
    Done(Compared),
    Failed {
        /// 0 is the left folder, 1 the right one.
        side: usize,
        code: &'static str,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Compared {
    /// A folder that only one side has stands for all in it.
    pub pairs: Vec<Pair>,
    /// Links and folders that could not be read.
    pub left_out: u64,
}

/// Two texts and which lines belong together.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Texts {
    pub left: Vec<String>,
    pub right: Vec<String>,
    pub rows: Vec<Beside>,
}

impl Compare {
    /// Dropping the answer stops the work.
    pub fn folders(self, left: ItemPath, right: ItemPath, by: By) -> io::Result<Running<Comparing>> {
        Running::start("compare", move |events, cancel| {
            let job = Job::start(events::COMPARE_RUN);
            match folders(&left, &right, by, events, cancel) {
                Ok(Some(done)) => {
                    job.done(Some(done.pairs.len() as u64));
                    events.send(Comparing::Done(done));
                }
                Ok(None) => {}
                Err((side, code)) => {
                    job.failed(code);
                    events.send(Comparing::Failed { side, code });
                }
            }
        })
    }

    /// The error is a short code: `not_text`, `too_large`, or why a file cannot be read.
    pub fn texts(self, left: ItemPath, right: ItemPath) -> io::Result<Running<Result<Texts, &'static str>>> {
        Running::start("compare texts", move |events, cancel| {
            let job = Job::start(events::COMPARE_RUN);
            let read = || -> Result<Texts, &'static str> {
                let (left, right) = (lines(&left, cancel)?, lines(&right, cancel)?);
                let rows = side_by_side(&left, &right);
                Ok(Texts { left, right, rows })
            };
            let texts = read();
            match &texts {
                _ if cancel.is_stopped() => return,
                Ok(texts) => job.done(Some(texts.rows.len() as u64)),
                Err(code) => job.failed(code),
            }
            events.send(texts);
        })
    }
}

fn folders(
    left: &Path,
    right: &Path,
    by: By,
    events: &Events<Comparing>,
    cancel: &Cancel,
) -> Result<Option<Compared>, (usize, &'static str)> {
    let mut found = |count| _ = events.send(Comparing::Looking(count));
    let Some(([one, other], left_out)) = trees::read_both([left, right], &[], cancel, &mut found)? else {
        return Ok(None);
    };
    // Reading comes last, and only for files that may be the same.
    let total = if by == By::Content {
        let sizes = pairs(one.clone(), other.clone(), By::Size, &mut |_, _| None);
        sizes.iter().filter_map(|pair| (pair.right?.size == pair.left?.size).then_some(pair.left?.size)).sum()
    } else {
        0
    };
    let (mut done, mut told) = (0, Instant::now());
    let mut same_content = |path: &Path, size: u64| {
        let (one, other) = (left.join(path), right.join(path));
        let same = is_identical(&one, &other, &|| cancel.is_stopped());
        done += size;
        if told.elapsed() >= TELL_EVERY {
            told = Instant::now();
            events.send(Comparing::Reading { done, total });
        }
        // "No" also means that a file could not be read.
        (same || is_readable(&one) && is_readable(&other)).then_some(same)
    };
    let pairs = without_inner(pairs(one, other, by, &mut same_content));
    Ok((!cancel.is_stopped()).then_some(Compared { pairs, left_out }))
}

fn is_readable(path: &Path) -> bool {
    backend_system::operations::open_local(path).is_ok()
}

fn lines(path: &Path, cancel: &Cancel) -> Result<Vec<String>, &'static str> {
    let file = PreviewFile::open(path).map_err(|error| error.code())?;
    if file.size() > LARGEST_TEXT {
        return Err("too_large");
    }
    // All at once: reading line by line would ask the disk for the same places many times.
    let mut bytes = vec![0; file.size() as usize];
    let mut length = 0;
    while length < bytes.len() {
        match file.read_at(length as u64, &mut bytes[length..]).map_err(|_| "read_failed")? {
            0 => break,
            got => length += got,
        }
    }
    bytes.truncate(length);
    let read = |position: u64, buffer: &mut [u8]| {
        let rest = bytes.get(position as usize..).unwrap_or_default();
        let length = rest.len().min(buffer.len());
        buffer[..length].copy_from_slice(&rest[..length]);
        Ok(length)
    };
    let text = TextFile::open(length as u64, &read).map_err(|_| "read_failed")?.ok_or("not_text")?;
    let (mut lines, mut at) = (Vec::new(), Some(0));
    while let Some(position) = at.filter(|_| !cancel.is_stopped()) {
        let page = text.lines_from(position, LINES, &read).map_err(|_| "read_failed")?;
        lines.extend(page.lines.into_iter().map(|line| line.text));
        at = page.next;
    }
    Ok(lines)
}

#[cfg(test)]
#[path = "../tests/unit/compare.rs"]
mod tests;
