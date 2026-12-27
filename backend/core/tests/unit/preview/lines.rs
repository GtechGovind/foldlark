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
