//! Unpacks the streams of a PDF file.

use miniz_oxide::inflate::decompress_to_vec_zlib_with_limit;

use super::object::{Dict, digit};

/// What one stream may unpack to. The text of a page is far smaller.
const MOST: usize = 64 << 20;

/// `None` for pictures and what we do not know. `facts` belong to this step.
pub fn unpack(bytes: Vec<u8>, name: &str, facts: Option<&Dict>) -> Option<Vec<u8>> {
    match name {
        "FlateDecode" | "Fl" => Some(guess(inflate(&bytes), facts)),
        "LZWDecode" | "LZW" => Some(guess(lzw(&bytes, number(facts, "EarlyChange", 1) != 0), facts)),
        "ASCII85Decode" | "A85" => Some(ascii85(&bytes)),
        "ASCIIHexDecode" | "AHx" => {
            let digits: Vec<u8> =
                bytes.iter().take_while(|byte| **byte != b'>').filter_map(|byte| digit(*byte)).collect();
            Some(digits.chunks(2).map(|pair| pair[0] << 4 | pair.get(1).copied().unwrap_or(0)).collect())
        }
        "RunLengthDecode" | "RL" => Some(run_length(&bytes)),
        "Crypt" => Some(bytes),
        _ => None,
    }
}

/// What there is of it. A damaged end does not make the beginning useless.
fn inflate(bytes: &[u8]) -> Vec<u8> {
    decompress_to_vec_zlib_with_limit(bytes, MOST).unwrap_or_else(|error| {
        // After the last good byte, the rest of the room is still zero.
        let mut good = error.output;
        good.truncate(good.iter().rposition(|byte| *byte != 0).map_or(0, |last| last + 1));
        good
    })
}

fn number(facts: Option<&Dict>, name: &str, usual: usize) -> usize {
    facts.and_then(|facts| facts.get(name)?.number()).map_or(usual, |number| number as usize)
}

/// Undoes the step that writes only the differences to the row before.
fn guess(bytes: Vec<u8>, facts: Option<&Dict>) -> Vec<u8> {
    let kind = number(facts, "Predictor", 1);
    if kind < 2 {
        return bytes;
    }
    let bits = number(facts, "Colors", 1).clamp(1, 32) * number(facts, "BitsPerComponent", 8).clamp(1, 16);
    let step = bits.div_ceil(8);
    let row = (bits * number(facts, "Columns", 1).clamp(1, 1 << 20)).div_ceil(8);
    if kind == 2 {
        let mut bytes = bytes;
        for row in bytes.chunks_mut(row) {
            for at in step..row.len() {
                row[at] = row[at].wrapping_add(row[at - step]);
            }
        }
        return bytes;
    }
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut above = vec![0; row];
    for line in bytes.chunks(row + 1) {
        let (how, line) = (line[0], &line[1..]);
        let mut now = vec![0; row];
        for (at, byte) in line.iter().enumerate() {
            let left = if at >= step { now[at - step] } else { 0 };
            let corner = if at >= step { above[at - step] } else { 0 };
            let up = above[at];
            let add = match how {
                1 => left,
                2 => up,
                3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
                4 => paeth(left, up, corner),
                _ => 0,
            };
            now[at] = byte.wrapping_add(add);
        }
        out.extend_from_slice(&now[..line.len()]);
        above = now;
    }
    out
}

fn paeth(left: u8, up: u8, corner: u8) -> u8 {
    let guess = i16::from(left) + i16::from(up) - i16::from(corner);
    let far = |from: u8| (guess - i16::from(from)).abs();
    if far(left) <= far(up) && far(left) <= far(corner) {
        left
    } else if far(up) <= far(corner) {
        up
    } else {
        corner
    }
}

fn ascii85(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() / 5 * 4);
    let (mut group, mut count) = (0_u32, 0);
    for byte in bytes {
        match byte {
            b'~' => break,
            b'z' if count == 0 => out.extend([0; 4]),
            b'!'..=b'u' => {
                group = group.wrapping_mul(85).wrapping_add(u32::from(byte - b'!'));
                count += 1;
                if count == 5 {
                    out.extend(group.to_be_bytes());
                    (group, count) = (0, 0);
                }
            }
            _ => {}
        }
    }
    if count > 1 {
        for _ in count..5 {
            group = group.wrapping_mul(85).wrapping_add(84);
        }
        out.extend(&group.to_be_bytes()[..count - 1]);
    }
    out
}

fn run_length(bytes: &[u8]) -> Vec<u8> {
    let (mut out, mut at) = (Vec::new(), 0);
    while let Some(length) = bytes.get(at).map(|length| usize::from(*length)).filter(|length| *length != 128) {
        at += 1;
        if length < 128 {
            out.extend(&bytes[at.min(bytes.len())..(at + length + 1).min(bytes.len())]);
            at += length + 1;
        } else if let Some(byte) = bytes.get(at) {
            out.extend(std::iter::repeat_n(*byte, 257 - length));
            at += 1;
        }
        if out.len() > MOST {
            break;
        }
    }
    out
}

fn lzw(bytes: &[u8], early: bool) -> Vec<u8> {
    const CLEAR: usize = 256;
    const END: usize = 257;
    // Each entry is a place in `out` and a length, because every text in the table was written before.
    let mut table: Vec<(usize, usize)> = Vec::new();
    let mut out: Vec<u8> = Vec::new();
    let (mut bits, mut held, mut width) = (0_u32, 0, 9);
    let mut last: Option<(usize, usize)> = None;
    for byte in bytes {
        bits = bits << 8 | u32::from(*byte);
        held += 8;
        if held < width {
            continue;
        }
        held -= width;
        let code = (bits >> held) as usize & ((1 << width) - 1);
        bits &= (1 << held) - 1;
        let start = out.len();
        match code {
            CLEAR => {
                table.clear();
                (width, last) = (9, None);
                continue;
            }
            END => break,
            ..CLEAR => out.push(code as u8),
            _ => {
                let known = table.get(code - 258).copied();
                // A code can name the text that it is about to make.
                let Some((from, length)) = known.or(last.map(|(from, length)| (from, length + 1))) else { break };
                for at in from..from + length {
                    out.push(out[at]);
                }
            }
        }
        if let Some((from, length)) = last {
            table.push((from, length + 1));
        }
        last = Some((start, out.len() - start));
        let next = table.len() + 258 + usize::from(early);
        width = match next {
            2048.. => 12,
            1024.. => 11,
            512.. => 10,
            _ => 9,
        };
        if out.len() > MOST || table.len() > 4096 {
            break;
        }
    }
    out
}

#[cfg(test)]
#[path = "../../tests/unit/pdf/filter.rs"]
mod tests;
