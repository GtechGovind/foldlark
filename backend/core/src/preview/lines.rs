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
mod tests {
    use super::*;
    use std::cell::Cell;

    fn reader(bytes: &[u8]) -> impl Fn(u64, &mut [u8]) -> io::Result<usize> {
        move |position, buffer| {
            let rest = bytes.get(position as usize..).unwrap_or_default();
            let length = rest.len().min(buffer.len());
            buffer[..length].copy_from_slice(&rest[..length]);
            Ok(length)
        }
    }

    fn open(bytes: &[u8]) -> TextFile {
        TextFile::open(bytes.len() as u64, &reader(bytes)).unwrap().unwrap()
    }

    /// Reads the whole file page by page.
    fn all(bytes: &[u8], count: usize) -> Vec<Line> {
        let file = open(bytes);
        let mut lines = Vec::new();
        let mut next = Some(0);
        while let Some(position) = next {
            let page = file.lines_from(position, count, &reader(bytes)).unwrap();
            assert!(page.next.is_none_or(|next| next > position));
            lines.extend(page.lines);
            next = page.next;
        }
        lines
    }

    fn texts(lines: &[Line]) -> Vec<&str> {
        lines.iter().map(|line| line.text.as_str()).collect()
    }

    fn utf16(text: &str) -> Vec<u8> {
        [0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect()
    }

    #[test]
    fn small_files() {
        assert!(all(b"", 10).is_empty());
        assert!(all(&[0xEF, 0xBB, 0xBF], 10).is_empty());
        assert_eq!(texts(&all(b"one", 10)), ["one"]);
        assert_eq!(texts(&all(b"\none\r\n\ntwo\n", 1)), ["", "one", "", "two"]);
        assert_eq!(texts(&all(&utf16("eins\r\nzwei"), 1)), ["eins", "zwei"]);
    }

    #[test]
    fn lines_match_a_plain_split_and_scrolling_up_finds_the_same_ones() {
        // Lengths from 0 to 899 move line ends across every place in a block.
        let expected: Vec<String> = (0..900).map(|length| "ü".repeat(length)).collect();
        for bytes in [expected.join("\n").into_bytes(), utf16(&expected.join("\r\n"))] {
            let lines = all(&bytes, 37);
            assert_eq!(texts(&lines), expected);

            let file = open(&bytes);
            for (above, line) in [(0, 899), (1, 899), (250, 700), (700, 700), (900, 700)] {
                let start = file.back(lines[line].position + 1, above, &reader(&bytes)).unwrap();
                assert_eq!(start, lines[line.saturating_sub(above)].position);
            }
        }
    }

    #[test]
    fn one_endless_line_is_cut_into_pieces_without_breaking_letters() {
        let text = "a日😀".repeat(20_000);
        for bytes in [text.clone().into_bytes(), utf16(&text)] {
            let lines = all(&bytes, 5);
            assert!(lines.len() > 20);
            assert!(lines.iter().all(|line| line.text.len() < 4 * BLOCK as usize));
            assert_eq!(texts(&lines).concat(), text);
            let last = lines[lines.len() - 1].position;
            assert_eq!(open(&bytes).back(last, 3, &reader(&bytes)).unwrap(), lines[lines.len() - 4].position);
        }
    }

    #[test]
    fn a_two_gigabyte_file_opens_and_jumps_after_reading_a_little() {
        // Made up while reading: every line is 64 bytes and holds its own number.
        let size = 2 << 30;
        let total = Cell::new(0);
        let read = |position: u64, buffer: &mut [u8]| {
            let length = buffer.len().min((size - position) as usize);
            for (index, byte) in buffer[..length].iter_mut().enumerate() {
                let at = position + index as u64;
                let line = format!("{:063}\n", at / 64);
                *byte = line.as_bytes()[(at % 64) as usize];
            }
            total.set(total.get() + length);
            Ok(length)
        };
        let file = TextFile::open(size, &read).unwrap().unwrap();
        for position in [0, size / 2 + 13, size] {
            let page = file.lines_from(position, 50, &read).unwrap();
            assert_eq!(page.lines[0].text.parse::<u64>().unwrap(), position.min(size - 1) / 64);
        }
        assert!(total.get() < 200 * 1024);
    }

    #[test]
    fn a_file_that_shrinks_or_fails_while_shown_gives_what_is_left() {
        let bytes = b"line\n".repeat(10_000);
        let file = open(&bytes);
        assert_eq!(file.lines_from(0, 5000, &reader(b"line\nli")).unwrap().lines.len(), 2);
        assert!(file.lines_from(40_000, 10, &reader(b"")).unwrap().lines.is_empty());
        assert_eq!(file.back(40_000, 10, &reader(b"")).unwrap(), 0);
        assert!(file.lines_from(0, 5, &|_, _| Err(io::ErrorKind::PermissionDenied.into())).is_err());
    }
}
