//! Serves lines of a text file of any size by byte position, without reading the rest.
//!
//! The file is looked at in small blocks. A line ends after a line feed. A block without one also
//! ends the line, so a file that is one endless line can still be shown. Both rules need only the
//! bytes around them, so scrolling up and down finds the same lines.

use super::encoding::{Encoding, detect};
use std::io;

const BLOCK: u64 = 4096;
/// How much is looked at to decide what the file is.
const HEAD: u64 = 16 * BLOCK;

/// Fills the buffer from a position in the file and returns how many bytes it got.
/// Fewer than asked means the end of the file.
type Read<'a> = &'a dyn Fn(u64, &mut [u8]) -> io::Result<usize>;

/// A text file being shown. It holds no lines and no open file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextFile {
    size: u64,
    encoding: Encoding,
    /// Where the text begins, after the encoding mark.
    start: u64,
}

/// One line, or a piece of a very long one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// The byte where it begins.
    pub position: u64,
    /// Without the line end.
    pub text: String,
}

/// Some lines in a row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub lines: Vec<Line>,
    /// Where the next page begins. `None` at the end of the file.
    pub next: Option<u64>,
}

impl TextFile {
    /// Looks at the first 64 KB. Returns `None` when the file is not text.
    pub fn open(size: u64, read: Read) -> io::Result<Option<Self>> {
        let head = read_part(0, size.min(HEAD), read)?;
        let found = detect(&head, size <= HEAD);
        Ok(found.map(|(encoding, mark)| Self { size, encoding, start: mark as u64 }))
    }

    /// The encoding that was found.
    pub fn encoding(&self) -> Encoding {
        self.encoding
    }

    /// Up to `count` lines, from the line that holds the byte at `position`.
    pub fn lines_from(&self, position: u64, count: usize, read: Read) -> io::Result<Page> {
        let first = self.line_start(position, read)?;
        let mut lines = Vec::new();
        let mut line_start = first;
        let mut line = Vec::new();
        let mut block = first - first % BLOCK;
        while block < self.size {
            let (bytes, starts) = self.block(block, read)?;
            let mut from = line_start.saturating_sub(block) as usize;
            for start in starts.into_iter().filter(|start| *start > first) {
                let to = (start - block) as usize;
                line.extend_from_slice(bytes.get(from..to).unwrap_or_default());
                lines.push(self.line(line_start, &line));
                if lines.len() >= count {
                    return Ok(Page { lines, next: Some(start) });
                }
                line.clear();
                (line_start, from) = (start, to);
            }
            line.extend_from_slice(bytes.get(from..).unwrap_or_default());
            if bytes.len() < BLOCK as usize {
                // The end, also when the file became shorter while it is shown.
                break;
            }
            block += BLOCK;
        }
        if !line.is_empty() {
            lines.push(self.line(line_start, &line));
        }
        Ok(Page { lines, next: None })
    }

    /// Where the line `count` lines above the one at `position` begins, for scrolling up.
    pub fn back(&self, position: u64, count: usize, read: Read) -> io::Result<u64> {
        let mut left = count;
        let mut start = self.line_start(position, read)?;
        let mut block = start - start % BLOCK;
        while left > 0 {
            let (_, starts) = self.block(block, read)?;
            let below = start;
            for found in starts.into_iter().rev().filter(|found| *found < below).take(left) {
                left -= 1;
                start = found;
            }
            if block == 0 {
                break;
            }
            block -= BLOCK;
        }
        Ok(start)
    }

    /// Where the line that holds the byte at `position` begins.
    fn line_start(&self, position: u64, read: Read) -> io::Result<u64> {
        let position = position.min(self.size.saturating_sub(1));
        let mut block = position - position % BLOCK;
        loop {
            let (_, starts) = self.block(block, read)?;
            if let Some(start) = starts.into_iter().rev().find(|start| *start <= position) {
                return Ok(start);
            }
            if block == 0 {
                return Ok(self.start);
            }
            block -= BLOCK;
        }
    }

    /// The bytes of one block, and where lines begin in it.
    fn block(&self, position: u64, read: Read) -> io::Result<(Vec<u8>, Vec<u64>)> {
        let unit = self.encoding.unit();
        let is_newline = |letter: &[u8]| self.encoding.is_newline(letter);
        // The block before decides whether a long line is cut here.
        let before_length = position.min(BLOCK);
        let length = before_length + BLOCK.min(self.size - position);
        let mut before = read_part(position - before_length, length, read)?;
        let bytes = before.split_off(before.len().min(before_length as usize));

        let mut starts = Vec::new();
        if position == 0 {
            starts.push(self.start);
        } else if !before.chunks_exact(unit).any(is_newline) && !is_newline(&bytes) {
            starts.push(position + self.encoding.rest_of_letter(&bytes) as u64);
        }
        let newlines = bytes.chunks_exact(unit).enumerate().filter(|(_, letter)| is_newline(letter));
        starts.extend(newlines.map(|(index, _)| position + ((index + 1) * unit) as u64));
        starts.retain(|start| *start < self.size);
        Ok((bytes, starts))
    }

    fn line(&self, position: u64, bytes: &[u8]) -> Line {
        let mut text = self.encoding.decode(bytes);
        if text.ends_with('\n') {
            text.pop();
            if text.ends_with('\r') {
                text.pop();
            }
        }
        Line { position, text }
    }
}

fn read_part(position: u64, length: u64, read: Read) -> io::Result<Vec<u8>> {
    let mut bytes = vec![0; length as usize];
    let got = read(position, &mut bytes)?;
    bytes.truncate(got);
    Ok(bytes)
}

#[cfg(test)]
#[path = "../../tests/unit/preview/lines.rs"]
mod tests;
