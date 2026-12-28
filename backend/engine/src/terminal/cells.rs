//! One letter of a terminal: how it looks and how much room it takes.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Color {
    /// The terminal's own.
    #[default]
    Own,
    /// One of the 16 colours that every terminal has: black, red, green, yellow, blue, magenta, cyan and
    /// white, and then the same again but brighter.
    Named(u8),
    Rgb(u8, u8, u8),
}

/// How a letter looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub color: Color,
    pub back: Color,
    pub is_bold: bool,
    pub is_italic: bool,
    pub is_underlined: bool,
    /// The two colours change places.
    pub is_inverse: bool,
}

/// One place on the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    pub letter: char,
    /// Accents and other signs that belong to the letter.
    pub marks: Option<Box<str>>,
    pub look: Look,
    /// The right half of a wide letter. It has no letter of its own.
    pub is_right_half: bool,
}

impl Cell {
    pub fn blank(look: Look) -> Self {
        // Of the look, an empty place shows only the colour behind it.
        Self { letter: ' ', marks: None, look: Look { back: look.back, ..Look::default() }, is_right_half: false }
    }
}

pub type Line = Vec<Cell>;

/// How many places a letter takes: none for a mark on the letter before it, and two for the wide letters of
/// East Asia and for pictures.
pub fn width(letter: char) -> usize {
    match u32::from(letter) {
        0x0300..=0x036F | 0x0483..=0x0489 | 0x0591..=0x05BD | 0x0610..=0x061A | 0x064B..=0x065F | 0x0E31 => 0,
        0x0E34..=0x0E3A | 0x0E47..=0x0E4E | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x200B..=0x200F => 0,
        0x20D0..=0x20FF | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F | 0x1F3FB..=0x1F3FF | 0xE0100..=0xE01EF => 0,
        0x1100..=0x115F | 0x231A..=0x231B | 0x23E9..=0x23EC | 0x25FD..=0x25FE | 0x2614..=0x2615 => 2,
        0x2648..=0x2653 | 0x26AA..=0x26AB | 0x26BD..=0x26BE | 0x26C4..=0x26C5 | 0x2705 | 0x274C | 0x2728 => 2,
        0x2753..=0x2755 | 0x2795..=0x2797 | 0x2B1B..=0x2B1C | 0x2B50 | 0x2B55 | 0x2E80..=0x303E => 2,
        0x3041..=0x33FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xA000..=0xA4CF | 0xA960..=0xA97F => 2,
        0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE6F | 0xFF01..=0xFF60 | 0xFFE0..=0xFFE6 => 2,
        0x1F300..=0x1F64F | 0x1F680..=0x1F6FF | 0x1F7E0..=0x1F7EB | 0x1F900..=0x1F9FF | 0x1FA70..=0x1FAFF => 2,
        0x20000..=0x3FFFD => 2,
        _ => 1,
    }
}
