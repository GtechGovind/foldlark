//! Draws the QR code of an address, after ISO/IEC 18004.
//!
//! Always the same kind: version 4 with 33 rows, which holds 62 bytes and still reads with 15 % of it damaged.
//! The longest address of a page has 51 bytes.

const SIZE: usize = 33;
const DATA: usize = 64;
/// The bytes are cut into two blocks, and each gets its own bytes for repair.
const BLOCK: usize = 32;
const REPAIR: usize = 18;
const LONGEST: usize = DATA - 2;

type Rows = [[bool; SIZE]; SIZE];

/// The rows from the top, true is dark. `None` when the text is too long.
pub fn draw(text: &str) -> Option<Vec<Vec<bool>>> {
    let bytes = with_repair(&data(text.as_bytes())?);
    let (blank, fixed) = frame();
    let drawings = (0..8).map(|mask| {
        let mut rows = blank;
        fill(&mut rows, &fixed, &bytes, mask);
        write_format(&mut rows, mask);
        rows
    });
    Some(drawings.min_by_key(effort)?.iter().map(|row| row.to_vec()).collect())
}

/// Says "bytes", how many, the text, and then fills up as the standard wants it.
fn data(text: &[u8]) -> Option<[u8; DATA]> {
    if text.len() > LONGEST {
        return None;
    }
    let mut data = [0; DATA];
    // Everything is moved by half a byte, because the first part takes only four bits.
    let whole = [&[text.len() as u8], text, &[0]].concat();
    let mut before = 0b0100;
    for (to, byte) in data.iter_mut().zip(&whole) {
        *to = before << 4 | byte >> 4;
        before = byte & 15;
    }
    for (to, fill) in data[text.len() + 2..].iter_mut().zip([0xEC, 0x11].into_iter().cycle()) {
        *to = fill;
    }
    Some(data)
}

/// Both blocks, one byte of each in turn, and then their bytes for repair in the same way.
fn with_repair(data: &[u8; DATA]) -> Vec<u8> {
    let (one, two) = data.split_at(BLOCK);
    let in_turn = |one: &[u8], two: &[u8]| one.iter().zip(two).flat_map(|(one, two)| [*one, *two]).collect::<Vec<_>>();
    [in_turn(one, two), in_turn(&repair(one, REPAIR), &repair(two, REPAIR))].concat()
}

/// What is left when the data is divided by the generator (Reed-Solomon).
fn repair(data: &[u8], count: usize) -> Vec<u8> {
    // The highest part is always 1 and left out.
    let mut generator = vec![0; count];
    generator[count - 1] = 1;
    let mut root = 1;
    for _ in 0..count {
        for at in 0..count {
            generator[at] = times(generator[at], root) ^ generator.get(at + 1).copied().unwrap_or(0);
        }
        root = times(root, 2);
    }
    let mut rest = vec![0; count];
    for byte in data {
        let factor = byte ^ rest.remove(0);
        rest.push(0);
        rest.iter_mut().zip(&generator).for_each(|(rest, part)| *rest ^= times(*part, factor));
    }
    rest
}

/// Multiplies in the field of 256 numbers that QR codes use.
fn times(one: u8, other: u8) -> u8 {
    (0..8).rev().fold(0, |sum: u8, bit| {
        let doubled = (sum << 1) ^ ((sum >> 7) * 0x1D);
        doubled ^ ((other >> bit & 1) * one)
    })
}

/// The parts that are the same in every code of this size, and which places they take.
fn frame() -> (Rows, Rows) {
    let (mut rows, mut fixed) = ([[false; SIZE]; SIZE], [[false; SIZE]; SIZE]);
    let mut set = |row: usize, column: usize, dark: bool| {
        rows[row][column] = dark;
        fixed[row][column] = true;
    };
    for at in 0..SIZE {
        set(6, at, at % 2 == 0);
        set(at, 6, at % 2 == 0);
    }
    // The three large corners with a light line around them.
    for (top, left) in [(0, 0), (0, SIZE - 7), (SIZE - 7, 0)] {
        for row in top.saturating_sub(1)..(top + 8).min(SIZE) {
            for column in left.saturating_sub(1)..(left + 8).min(SIZE) {
                let ring = (row as i32 - top as i32 - 3).abs().max((column as i32 - left as i32 - 3).abs());
                set(row, column, ring != 2 && ring != 4);
            }
        }
    }
    // The small one.
    for row in 0..5_usize {
        for column in 0..5_usize {
            set(24 + row, 24 + column, row.abs_diff(2).max(column.abs_diff(2)) != 1);
        }
    }
    // Room for the format, and one place that is always dark.
    for bit in 0..15 {
        for (row, column) in format_places(bit) {
            set(row, column, false);
        }
    }
    set(SIZE - 8, 8, true);
    (rows, fixed)
}

/// Writes the bytes from the right to the left, up and down in columns of two.
fn fill(rows: &mut Rows, fixed: &Rows, bytes: &[u8], mask: u8) {
    let mut bits = bytes.iter().flat_map(|byte| (0..8).rev().map(move |bit| byte >> bit & 1 == 1));
    let mut up = true;
    for right in [32, 30, 28, 26, 24, 22, 20, 18, 16, 14, 12, 10, 8, 5, 3, 1] {
        for step in 0..SIZE {
            let row = if up { SIZE - 1 - step } else { step };
            for column in [right, right - 1] {
                if !fixed[row][column] {
                    // The last few places stay without data.
                    rows[row][column] = bits.next().unwrap_or(false) ^ is_turned(mask, row, column);
                }
            }
        }
        up = !up;
    }
}

/// Turning some places around avoids patterns that confuse a camera.
fn is_turned(mask: u8, row: usize, column: usize) -> bool {
    let product = row * column;
    match mask {
        0 => (row + column).is_multiple_of(2),
        1 => row.is_multiple_of(2),
        2 => column.is_multiple_of(3),
        3 => (row + column).is_multiple_of(3),
        4 => (row / 2 + column / 3).is_multiple_of(2),
        5 => product % 2 + product % 3 == 0,
        6 => (product % 2 + product % 3).is_multiple_of(2),
        _ => ((row + column) % 2 + product % 3).is_multiple_of(2),
    }
}

/// Which mask was used, twice. The two bits before it stand for 15 % repair and are zero.
fn write_format(rows: &mut Rows, mask: u8) {
    let mask = u32::from(mask);
    let rest = (0..10).fold(mask, |rest, _| (rest << 1) ^ ((rest >> 9) * 0x537));
    let format = (mask << 10 | rest) ^ 0x5412;
    for bit in 0..15 {
        for (row, column) in format_places(bit) {
            rows[row][column] = format >> bit & 1 == 1;
        }
    }
}

fn format_places(bit: usize) -> [(usize, usize); 2] {
    let first = match bit {
        0..=5 => (bit, 8),
        6 => (7, 8),
        7 => (8, 8),
        8 => (8, 7),
        _ => (8, 14 - bit),
    };
    [first, if bit < 8 { (8, SIZE - 1 - bit) } else { (SIZE - 15 + bit, 8) }]
}

/// How hard it is to read, by the four rules of the standard.
fn effort(rows: &Rows) -> usize {
    let turned: Rows = std::array::from_fn(|row| std::array::from_fn(|column| rows[column][row]));
    let lines = rows.iter().chain(&turned).map(line_effort).sum::<usize>();
    let same = |row: usize, column: usize| {
        [(0, 1), (1, 0), (1, 1)].iter().all(|(down, right)| rows[row + down][column + right] == rows[row][column])
    };
    let squares = (0..SIZE - 1).map(|row| (0..SIZE - 1).filter(|column| same(row, *column)).count()).sum::<usize>();
    let dark = rows.iter().flatten().filter(|dark| **dark).count();
    let off = (dark * 20).abs_diff(SIZE * SIZE * 10) / (SIZE * SIZE);
    lines + squares * 3 + off * 10
}

/// Five or more of one colour, and what looks like a corner.
fn line_effort(line: &[bool; SIZE]) -> usize {
    const CORNER: [bool; 11] = [true, false, true, true, true, false, true, false, false, false, false];
    let runs = line.chunk_by(|one, other| one == other).map(<[bool]>::len);
    let runs = runs.filter(|run| *run >= 5).map(|run| run - 2).sum::<usize>();
    let corners =
        line.windows(CORNER.len()).filter(|part| part.iter().eq(&CORNER) || part.iter().eq(CORNER.iter().rev()));
    runs + corners.count() * 40
}

#[cfg(test)]
#[path = "../../tests/unit/page/qr.rs"]
mod tests;
