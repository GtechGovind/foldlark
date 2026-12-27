//! Text of any size, cut into rows that fit the window. Reads only the part that is shown.

use std::{cell::RefCell, io, path::Path, sync::Arc};

use backend_core::preview::{Encoding, TextFile};
use backend_system::media::{MediaError, PreviewFile};

use crate::Cancel;

/// Lines read above and below the wanted place, a few screens of them.
const ABOVE: usize = 200;
const LINES: usize = 600;
/// Read at once. The line search looks at the same places several times.
const PART: u64 = 64 << 10;
const COUNT_PART: u64 = 1 << 20;
/// Line numbers need every line before. Further away from a known one they are left out.
const COUNT_LIMIT: u64 = 64 << 20;
const TAB: usize = 4;

/// A text file being shown. It keeps nothing open, so others can change or delete the file.
#[derive(Clone, Debug)]
pub struct OpenText {
    path: Arc<Path>,
    size: u64,
    file: TextFile,
}

/// Which part of a text to read.
#[derive(Clone, Copy, Debug)]
pub struct RowsWanted {
    /// A byte of the line to look around.
    pub position: u64,
    /// Letters in a row. Longer lines continue on the next row.
    pub columns: usize,
    /// The place and number of a line that is known. The first is `(0, 1)`.
    pub known: (u64, u64),
}

#[derive(Clone, Debug)]
pub struct Rows {
    pub rows: Vec<Row>,
    /// Nothing comes before the first row.
    pub from_start: bool,
    /// Nothing comes after the last row.
    pub to_end: bool,
}

#[derive(Clone, Debug)]
pub struct Row {
    /// Where the line begins in the file. Rows of one line share it.
    pub position: u64,
    /// Only on the first row of a line, and only when it is known.
    pub number: Option<u64>,
    pub text: Arc<str>,
}

impl OpenText {
    /// Looks at the beginning. Returns `None` when the file is not text.
    pub(super) fn open(path: &Path) -> Result<Option<Self>, MediaError> {
        let parts = Parts::open(path)?;
        let size = parts.file.size();
        let file = TextFile::open(size, &|position, buffer| parts.read(position, buffer))?;
        Ok(file.map(|file| Self { path: path.into(), size, file }))
    }

    /// Bytes in the file when it was opened.
    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn encoding(&self) -> Encoding {
        self.file.encoding()
    }

    pub(super) fn first_rows(&self, columns: usize, cancel: &Cancel) -> Result<Rows, MediaError> {
        self.rows(&RowsWanted { position: 0, columns, known: (0, 1) }, cancel)
    }

    pub(super) fn rows(&self, wanted: &RowsWanted, cancel: &Cancel) -> Result<Rows, MediaError> {
        let parts = Parts::open(&self.path)?;
        if parts.file.size() < self.size {
            // It was cut since, and the places in it are no longer right.
            return Err(MediaError::ReadFailed);
        }
        let read = |position: u64, buffer: &mut [u8]| parts.read(position, buffer);
        let start = self.file.back(wanted.position, ABOVE, &read)?;
        let page = self.file.lines_from(start, LINES, &read)?;
        let mut number = self.number_at(start, wanted.known, &parts.file, cancel)?;
        let mut rows = Vec::with_capacity(page.lines.len());
        for (index, line) in page.lines.into_iter().enumerate() {
            // A very long line comes in pieces, and only its first piece has the number.
            let is_start = self.starts_line(line.position, &parts)?;
            if index > 0 && is_start {
                number = number.map(|number| number + 1);
            }
            let mut number = number.filter(|_| is_start);
            for_each_row(&line.text, wanted.columns.max(1), |text| {
                rows.push(Row { position: line.position, number: number.take(), text: text.into() });
            });
        }
        // Without going back a line, the place is the first one.
        let from_start = self.file.back(start, 1, &read)? == start;
        Ok(Rows { rows, from_start, to_end: page.next.is_none() })
    }

    fn starts_line(&self, position: u64, parts: &Parts) -> io::Result<bool> {
        let unit = self.unit();
        if position < 2 * unit as u64 {
            return Ok(true);
        }
        let mut before = vec![0; unit];
        parts.read(position - unit as u64, &mut before)?;
        // The encoding mark is not a line end, but nothing comes before it either.
        Ok(is_newline(self.encoding(), &before) || self.file.back(position, 1, &|p, b| parts.read(p, b))? == position)
    }

    /// The number of the line at `position`, counted from the known line or from the start.
    fn number_at(
        &self,
        position: u64,
        known: (u64, u64),
        file: &PreviewFile,
        cancel: &Cancel,
    ) -> Result<Option<u64>, MediaError> {
        let (known_at, known_number) = if known.0.abs_diff(position) <= position { known } else { (0, 1) };
        if known_at.abs_diff(position) > COUNT_LIMIT {
            return Ok(None);
        }
        let mut lines = 0;
        let (mut at, end) = (known_at.min(position), known_at.max(position));
        let mut part = vec![0; COUNT_PART.min(end - at) as usize];
        while at < end {
            if cancel.is_stopped() {
                return Err(MediaError::Stopped);
            }
            let length = part.len().min((end - at) as usize);
            let got = file.read_at(at, &mut part[..length])?;
            if got == 0 {
                break;
            }
            let encoding = self.encoding();
            lines += part[..got].chunks_exact(self.unit()).filter(|unit| is_newline(encoding, unit)).count() as u64;
            at += got as u64;
        }
        // The file may have changed since, and then there is no right answer.
        Ok(if known_at <= position { Some(known_number + lines) } else { known_number.checked_sub(lines) })
    }

    fn unit(&self) -> usize {
        if matches!(self.encoding(), Encoding::Utf16Le | Encoding::Utf16Be) { 2 } else { 1 }
    }
}

fn is_newline(encoding: Encoding, unit: &[u8]) -> bool {
    match encoding {
        Encoding::Utf16Le => unit == [b'\n', 0],
        Encoding::Utf16Be => unit == [0, b'\n'],
        Encoding::Utf8 | Encoding::Windows1252 => unit == *b"\n",
    }
}

/// Cuts a line into rows of `columns` letters. Wide letters, such as Chinese ones, count twice.
fn for_each_row(line: &str, columns: usize, mut row: impl FnMut(&str)) {
    let mut text = String::with_capacity(line.len().min(4 * columns));
    let mut used = 0;
    for letter in line.chars() {
        let width = match letter {
            '\t' => TAB - used % TAB,
            letter if is_wide(letter) => 2,
            _ => 1,
        };
        if used + width > columns && used > 0 {
            row(&text);
            text.clear();
            used = 0;
        }
        match letter {
            '\t' => text.extend(std::iter::repeat_n(' ', width)),
            // They have no shape, and some would break the row.
            letter if letter.is_control() || matches!(letter, '\u{2028}' | '\u{2029}') => text.push(' '),
            letter => text.push(letter),
        }
        used += width;
    }
    row(&text);
}

fn is_wide(letter: char) -> bool {
    matches!(u32::from(letter),
        0x1100..=0x115F | 0x2E80..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE6F | 0xFF00..=0xFF60 | 0x1_F300..=0x1_FAFF
        | 0x2_0000..=0x3_FFFD)
}

/// A file that remembers the part it read last.
struct Parts {
    file: PreviewFile,
    last: RefCell<(u64, Vec<u8>)>,
}

impl Parts {
    fn open(path: &Path) -> Result<Self, MediaError> {
        Ok(Self { file: PreviewFile::open(path)?, last: RefCell::new((u64::MAX, Vec::new())) })
    }

    fn read(&self, position: u64, buffer: &mut [u8]) -> io::Result<usize> {
        let (start, bytes) = &mut *self.last.borrow_mut();
        let mut filled = 0;
        while filled < buffer.len() {
            let at = position + filled as u64;
            let part = at - at % PART;
            if *start != part {
                // Not valid until the read has worked.
                *start = u64::MAX;
                bytes.resize(PART as usize, 0);
                let got = self.file.read_at(part, bytes)?;
                bytes.truncate(got);
                *start = part;
            }
            let rest = bytes.get((at - part) as usize..).unwrap_or_default();
            if rest.is_empty() {
                break;
            }
            let length = rest.len().min(buffer.len() - filled);
            buffer[filled..filled + length].copy_from_slice(&rest[..length]);
            filled += length;
        }
        Ok(filled)
    }
}

#[cfg(test)]
mod tests {
    use super::super::samples::*;
    use super::*;
    use std::{fs::File, io::Write, time::Instant};

    fn rows(text: &OpenText, position: u64, known: (u64, u64)) -> Rows {
        text.rows(&RowsWanted { position, columns: 80, known }, &Cancel::default()).unwrap()
    }

    fn open(folder: &TestFolder, bytes: &[u8]) -> OpenText {
        OpenText::open(&folder.file("a.txt", bytes)).unwrap().unwrap()
    }

    #[test]
    fn numbers_are_right_from_any_known_line_in_every_encoding() {
        let folder = TestFolder::new();
        let text: String = (1..=20_000).map(|number| format!("line {number} é\r\n")).collect();
        let utf16 = |bytes: fn(u16) -> [u8; 2]| text.encode_utf16().flat_map(bytes).collect::<Vec<_>>();
        let latin = text.chars().map(|letter| letter as u8).collect();
        let marked = [&[0xEF, 0xBB, 0xBF], text.as_bytes()].concat();
        let marked16 = [&[0xFF, 0xFE][..], &utf16(u16::to_le_bytes)].concat();
        let all =
            [text.clone().into_bytes(), marked, marked16, utf16(u16::to_le_bytes), utf16(u16::to_be_bytes), latin];
        for bytes in all {
            let text = open(&folder, &bytes);
            let check = |rows: &Rows| {
                for row in &rows.rows {
                    assert_eq!(*row.text, format!("line {} é", row.number.unwrap()));
                }
            };
            let first = rows(&text, 0, (0, 1));
            check(&first);
            assert!(first.from_start && !first.to_end && first.rows[0].number == Some(1));

            let middle = rows(&text, text.size() / 2, (0, 1));
            check(&middle);
            assert!(!middle.from_start && !middle.to_end);
            // Going back from a known line, and forward again.
            let known = (middle.rows[0].position, middle.rows[0].number.unwrap());
            check(&rows(&text, text.size() / 3, known));
            let last = rows(&text, text.size(), known);
            check(&last);
            assert!(last.to_end && last.rows.last().unwrap().number == Some(20_000));
        }
    }

    #[test]
    fn long_lines_continue_on_rows_without_a_number() {
        let folder = TestFolder::new();
        let long = "x".repeat(20_000);
        let text = open(&folder, format!("a\tb\n{long}\n日本語\u{0}\n\nend").as_bytes());
        let rows = rows(&text, 0, (0, 1));
        let numbered: Vec<_> = rows.rows.iter().filter_map(|row| Some((row.number?, &*row.text))).collect();
        assert_eq!(numbered, [(1, "a   b"), (2, &long[..80]), (3, "日本語 "), (4, ""), (5, "end")]);
        let pieces: String = rows.rows.iter().map(|row| &*row.text).filter(|text| text.starts_with('x')).collect();
        assert_eq!(pieces, long);
        assert!(rows.rows.iter().all(|row| row.text.chars().count() <= 80));

        let mut wide = Vec::new();
        for_each_row("日本語ab", 4, |row| wide.push(row.to_owned()));
        assert_eq!(wide, ["日本", "語ab"]);
    }

    #[test]
    fn empty_and_tiny_files() {
        let folder = TestFolder::new();
        for (bytes, count) in [(&b""[..], 0), (b"\xEF\xBB\xBF", 0), (b"a", 1), (b"\n", 1), (b"a\n\nb", 3)] {
            let rows = rows(&open(&folder, bytes), 0, (0, 1));
            assert!(rows.from_start && rows.to_end);
            assert_eq!(rows.rows.len(), count);
        }
    }

    #[test]
    fn a_file_that_was_cut_is_an_error_and_not_an_empty_text() {
        let folder = TestFolder::new();
        let text = open(&folder, &b"a line\n".repeat(1000));
        folder.file("a.txt", b"new\n");
        let wanted = RowsWanted { position: 6000, columns: 80, known: (0, 1) };
        assert_eq!(text.rows(&wanted, &Cancel::default()).unwrap_err(), MediaError::ReadFailed);
    }

    #[test]
    fn a_two_gigabyte_file_opens_and_jumps_at_once() {
        let folder = TestFolder::new();
        let path = folder.path("big.log");
        let mut file = File::create(&path).unwrap();
        file.write_all(&b"one line of a log\n".repeat(10_000)).unwrap();
        // The rest is zeros that Windows does not write, so the test stays quick.
        file.set_len(2 << 30).unwrap();
        drop(file);
        let start = Instant::now();
        let text = OpenText::open(&path).unwrap().unwrap();
        assert_eq!(rows(&text, 0, (0, 1)).rows[2].number, Some(3));
        let far = rows(&text, 1 << 30, (0, 1));
        assert!(!far.rows.is_empty() && far.rows.iter().all(|row| row.number.is_none()));
        assert!(rows(&text, 2 << 30, (0, 1)).to_end);
        let took = start.elapsed();
        eprintln!("three places of 2 GB: {took:?}");
        // An unoptimised build on a busy PC needs up to two seconds, and reading all of the file far more than five.
        assert!(took.as_secs() < 5);
    }
}
