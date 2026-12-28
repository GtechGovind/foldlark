//! Reads what a console sends: text, and between it the codes that move, colour and clear.
//!
//! Codes that are not known are left out without a trace, as every terminal does.

use super::{
    cells::{Color, Look},
    screen::{Clear, Screen},
};

/// More numbers than this in one code mean nothing.
const MOST_NUMBERS: usize = 32;
/// Longer texts inside a code are cut off, so that a broken program cannot fill the memory.
const MOST_TEXT: usize = 4_096;

/// Something that the owner of the screen must do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said {
    /// The shell waits for the next command.
    Prompt,
    /// The console asks something, and this is the answer.
    Answer(&'static str),
}

#[derive(Debug, Default)]
enum State {
    #[default]
    Text,
    Escape,
    /// One more sign belongs to the code, which means nothing to us.
    Skip,
    /// Numbers, and then a letter that says what they are for.
    Code(Vec<u8>),
    /// A text up to the next bell or `ESC \`. `true` when it is one that we may know.
    Words(Vec<u8>, bool),
    /// The escape sign inside such a text.
    WordsEnd(Vec<u8>, bool),
}

/// Remembers where in a code the last piece of output ended.
#[derive(Debug, Default)]
pub struct Reader {
    state: State,
    /// The first bytes of a letter whose rest has not come yet.
    half: Vec<u8>,
}

impl Reader {
    /// Shows the next piece of output on `screen`.
    pub fn read(&mut self, output: &[u8], screen: &mut Screen, said: &mut dyn FnMut(Said)) {
        for byte in output {
            match std::mem::take(&mut self.state) {
                State::Text => self.text(*byte, screen),
                State::Escape => self.escape(*byte, screen),
                State::Skip => {}
                State::Code(mut code) => match byte {
                    0x40..=0x7E => run(&code, *byte, screen, said),
                    0x1B => self.state = State::Escape,
                    0x20..=0x3F if code.len() < MOST_TEXT => {
                        code.push(*byte);
                        self.state = State::Code(code);
                    }
                    // Such as a line feed inside of a code.
                    _ => {
                        control(*byte, screen);
                        self.state = State::Code(code);
                    }
                },
                State::Words(words, is_ours) if *byte == 0x07 => end_words(&words, is_ours, said),
                State::Words(words, is_ours) if *byte == 0x1B => self.state = State::WordsEnd(words, is_ours),
                State::Words(mut words, is_ours) => {
                    if words.len() < MOST_TEXT {
                        words.push(*byte);
                    }
                    self.state = State::Words(words, is_ours);
                }
                State::WordsEnd(words, is_ours) => {
                    end_words(&words, is_ours, said);
                    if *byte != b'\\' {
                        self.escape(*byte, screen);
                    }
                }
            }
        }
    }

    fn text(&mut self, byte: u8, screen: &mut Screen) {
        if byte == 0x1B {
            self.half.clear();
            self.state = State::Escape;
        } else if byte < 0x20 || byte == 0x7F {
            control(byte, screen);
        } else if byte < 0x80 {
            self.half.clear();
            screen.write(char::from(byte));
        } else {
            self.half.push(byte);
            match std::str::from_utf8(&self.half) {
                Ok(text) => {
                    text.chars().for_each(|letter| screen.write(letter));
                    self.half.clear();
                }
                // More of this letter will come.
                Err(error) if error.error_len().is_none() => {}
                Err(_) => {
                    screen.write(char::REPLACEMENT_CHARACTER);
                    self.half.clear();
                }
            }
        }
    }

    fn escape(&mut self, byte: u8, screen: &mut Screen) {
        match byte {
            b'[' => self.state = State::Code(Vec::new()),
            b']' => self.state = State::Words(Vec::new(), true),
            b'P' | b'X' | b'^' | b'_' => self.state = State::Words(Vec::new(), false),
            b' '..=b'/' => self.state = State::Skip,
            0x1B => self.state = State::Escape,
            b'7' => screen.saved = (screen.cursor, screen.look),
            b'8' => restore(screen),
            b'D' => screen.line_feed(),
            b'E' => {
                screen.go_to(0, screen.cursor.row);
                screen.line_feed();
            }
            b'M' => screen.reverse_line_feed(),
            _ => {}
        }
    }
}

fn restore(screen: &mut Screen) {
    let (cursor, look) = screen.saved;
    screen.go_to(cursor.column, cursor.row);
    screen.look = look;
}

fn control(byte: u8, screen: &mut Screen) {
    let row = screen.cursor.row;
    match byte {
        0x08 => screen.go_by(-1, 0),
        0x09 => screen.go_to((screen.cursor.column / 8 + 1) * 8, row),
        0x0A..=0x0C => screen.line_feed(),
        0x0D => screen.go_to(0, row),
        _ => {}
    }
}

fn end_words(words: &[u8], is_ours: bool, said: &mut dyn FnMut(Said)) {
    // The start of a prompt, as our own prompt function writes it.
    if is_ours && words == b"133;A" {
        said(Said::Prompt);
    }
}

/// Does what one code says. `code` is everything between `ESC [` and its last letter.
fn run(code: &[u8], last: u8, screen: &mut Screen, said: &mut dyn FnMut(Said)) {
    let is_private = code.first() == Some(&b'?');
    let text = std::str::from_utf8(code).unwrap_or_default().trim_start_matches('?');
    // Signs such as `>` or a space make it another code, and we know none of those.
    if text.bytes().any(|byte| !matches!(byte, b'0'..=b'9' | b';' | b':')) {
        return;
    }
    let numbers: Vec<usize> =
        text.split([';', ':']).take(MOST_NUMBERS).map(|number| number.parse().unwrap_or(0)).collect();
    let raw = |at: usize| numbers.get(at).copied().unwrap_or(0);
    // For most codes no number means one.
    let count = |at: usize| raw(at).clamp(1, 10_000);
    let (first, by) = (count(0), count(0).cast_signed());
    let (column, row) = (screen.cursor.column, screen.cursor.row);
    if is_private {
        if matches!(last, b'h' | b'l') {
            numbers.iter().for_each(|mode| set_mode(*mode, last == b'h', screen));
        }
        return;
    }
    match last {
        b'A' => screen.go_by(0, -by),
        b'B' | b'e' => screen.go_by(0, by),
        b'C' | b'a' => screen.go_by(by, 0),
        b'D' => screen.go_by(-by, 0),
        b'E' => screen.go_to(0, row + first),
        b'F' => screen.go_to(0, row.saturating_sub(first)),
        b'G' | b'`' => screen.go_to(first - 1, row),
        b'd' => screen.go_to(column, first - 1),
        b'H' | b'f' => screen.go_to(count(1) - 1, first - 1),
        b'J' if raw(0) == 3 => screen.clear_history(),
        b'J' => screen.clear_screen(part(raw(0))),
        b'K' => screen.clear_line(part(raw(0))),
        b'X' => screen.erase(column, first),
        b'P' => screen.remove_places(by),
        b'@' => screen.remove_places(-by),
        b'M' => screen.remove_lines(by),
        b'L' => screen.remove_lines(-by),
        b'S' => screen.scroll(by),
        b'T' => screen.scroll(-by),
        b'r' => screen.set_region(first - 1, raw(1).checked_sub(1).unwrap_or(usize::MAX)),
        b's' => screen.saved = (screen.cursor, screen.look),
        b'u' => restore(screen),
        b'm' => screen.look = look(screen.look, &numbers),
        // What kind of terminal this is. The console waits for the answer before it shows anything.
        b'c' => said(Said::Answer("\u{1b}[?61c")),
        b'n' if raw(0) == 5 => said(Said::Answer("\u{1b}[0n")),
        _ => {}
    }
}

fn part(number: usize) -> Clear {
    match number {
        0 => Clear::After,
        1 => Clear::Before,
        _ => Clear::All,
    }
}

fn set_mode(mode: usize, is_on: bool, screen: &mut Screen) {
    match mode {
        1 => screen.wants_app_keys = is_on,
        25 => screen.shows_cursor = is_on,
        47 | 1047 | 1049 => screen.show_other(is_on),
        2004 => screen.marks_paste = is_on,
        _ => {}
    }
}

/// Reads colours and styles.
fn look(old: Look, numbers: &[usize]) -> Look {
    let mut look = old;
    let mut numbers = numbers.iter().copied();
    while let Some(number) = numbers.next() {
        let named = |base: usize, bright: usize| Color::Named((number - base + bright) as u8);
        match number {
            0 => look = Look::default(),
            1 => look.is_bold = true,
            3 => look.is_italic = true,
            4 | 21 => look.is_underlined = true,
            7 => look.is_inverse = true,
            22 => look.is_bold = false,
            23 => look.is_italic = false,
            24 => look.is_underlined = false,
            27 => look.is_inverse = false,
            30..=37 => look.color = named(30, 0),
            90..=97 => look.color = named(90, 8),
            40..=47 => look.back = named(40, 0),
            100..=107 => look.back = named(100, 8),
            39 => look.color = Color::Own,
            49 => look.back = Color::Own,
            38 => look.color = other_color(&mut numbers).unwrap_or(look.color),
            48 => look.back = other_color(&mut numbers).unwrap_or(look.back),
            _ => {}
        }
    }
    look
}

/// One of 256 colours, or any colour by its three parts.
fn other_color(numbers: &mut impl Iterator<Item = usize>) -> Option<Color> {
    match numbers.next()? {
        5 => {
            let number = u8::try_from(numbers.next()?).ok()?;
            Some(match number {
                0..16 => Color::Named(number),
                // A cube with six steps for each part.
                16..232 => {
                    let step = |by: u8| match (number - 16) / by % 6 {
                        0 => 0,
                        step => 55 + 40 * step,
                    };
                    Color::Rgb(step(36), step(6), step(1))
                }
                232.. => {
                    let gray = 8 + 10 * (number - 232);
                    Color::Rgb(gray, gray, gray)
                }
            })
        }
        2 => {
            let mut part = || u8::try_from(numbers.next()?).ok();
            Some(Color::Rgb(part()?, part()?, part()?))
        }
        _ => None,
    }
}

#[cfg(test)]
#[path = "../../tests/unit/terminal/codes.rs"]
mod tests;
