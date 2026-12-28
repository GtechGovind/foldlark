//! The letters of a terminal, line by line, with those that have moved out at the top.

use std::collections::VecDeque;

/// Lines that can still be scrolled back to.
const MOST_HISTORY: usize = 5_000;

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
    fn blank(look: Look) -> Self {
        // Of the look, an empty place shows only the colour behind it.
        Self { letter: ' ', marks: None, look: Look { back: look.back, ..Look::default() }, is_right_half: false }
    }
}

pub type Line = Vec<Cell>;

/// Which part to clear, from the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clear {
    After,
    Before,
    All,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cursor {
    pub column: usize,
    pub row: usize,
}

/// What a terminal shows.
#[derive(Clone, Debug)]
pub struct Screen {
    columns: usize,
    rows: usize,
    /// Always `rows` lines of at least `columns` places.
    lines: VecDeque<Line>,
    history: VecDeque<Line>,
    pub(super) cursor: Cursor,
    /// The last place of a line was written, so the next letter begins a new line.
    wraps: bool,
    pub(super) look: Look,
    pub(super) saved: (Cursor, Look),
    /// The first and last row that scroll.
    region: (usize, usize),
    /// The normal screen, while a program such as an editor shows its own.
    behind: Option<(VecDeque<Line>, Cursor)>,
    pub(super) shows_cursor: bool,
    /// Pasted text must be marked, so that the shell does not run its lines at once.
    pub(super) marks_paste: bool,
    /// The arrow keys have other codes.
    pub(super) wants_app_keys: bool,
}

impl Screen {
    pub fn new(columns: u16, rows: u16) -> Self {
        let (columns, rows) = (usize::from(columns.max(1)), usize::from(rows.max(1)));
        Self {
            columns,
            rows,
            lines: std::iter::repeat_n(vec![Cell::blank(Look::default()); columns], rows).collect(),
            history: VecDeque::new(),
            cursor: Cursor::default(),
            wraps: false,
            look: Look::default(),
            saved: Default::default(),
            region: (0, rows - 1),
            behind: None,
            shows_cursor: true,
            marks_paste: false,
            wants_app_keys: false,
        }
    }

    pub fn size(&self) -> (usize, usize) {
        (self.columns, self.rows)
    }

    /// Where the next letter goes. `None` while the program hides it.
    pub fn cursor(&self) -> Option<Cursor> {
        self.shows_cursor.then_some(self.cursor)
    }

    /// Whether a program such as an editor uses the whole screen.
    pub fn has_other(&self) -> bool {
        self.behind.is_some()
    }

    /// Whether the arrow keys must send their other codes.
    pub fn wants_app_keys(&self) -> bool {
        self.wants_app_keys
    }

    /// How many lines there are above the screen.
    pub fn history(&self) -> usize {
        self.history.len()
    }

    /// A line, counted from the first one of the history.
    pub fn line(&self, at: usize) -> Option<&Line> {
        self.history.get(at).or_else(|| self.lines.get(at.checked_sub(self.history.len())?))
    }

    /// The text of a part of a line, without the empty places at its end.
    pub fn text(&self, at: usize, columns: std::ops::Range<usize>) -> String {
        let line = self.line(at).map(Vec::as_slice).unwrap_or_default();
        let part = line.get(columns.start.min(line.len())..columns.end.min(line.len())).unwrap_or_default();
        let mut text = String::new();
        for cell in part.iter().filter(|cell| !cell.is_right_half) {
            text.push(cell.letter);
            text.extend(cell.marks.as_deref());
        }
        text.truncate(text.trim_end().len());
        text
    }

    /// The window has another size. Lines stay as they are, and PowerShell draws its own again.
    pub fn resize(&mut self, columns: u16, rows: u16) {
        let (columns, rows) = (usize::from(columns.max(1)), usize::from(rows.max(1)));
        // Empty lines below the cursor go first. Then the ones at the top move out of sight.
        while self.lines.len() > rows && self.lines.len() > self.cursor.row + 1 {
            self.lines.pop_back();
        }
        while self.lines.len() > rows {
            if let Some(line) = self.lines.pop_front() {
                self.keep(line);
            }
            self.cursor.row = self.cursor.row.saturating_sub(1);
        }
        (self.columns, self.rows, self.region) = (columns, rows, (0, rows - 1));
        self.fill();
        self.cursor.column = self.cursor.column.min(columns - 1);
        self.wraps = false;
    }

    /// Makes up what is missing after a new size.
    fn fill(&mut self) {
        self.lines.truncate(self.rows);
        for line in self.lines.iter_mut().filter(|line| line.len() < self.columns) {
            line.resize(self.columns, Cell::blank(Look::default()));
        }
        self.lines.resize(self.rows, vec![Cell::blank(Look::default()); self.columns]);
    }

    /// Writes one letter at the cursor.
    pub(super) fn write(&mut self, letter: char) {
        let width = width(letter);
        if width == 0 {
            return self.mark(letter);
        }
        if self.wraps || self.cursor.column + width > self.columns {
            self.cursor.column = 0;
            self.line_feed();
        }
        let (Cursor { column, row }, look) = (self.cursor, self.look);
        self.tear(row, column);
        self.tear(row, column + width);
        let Some(line) = self.lines.get_mut(row) else { return };
        for (at, cell) in line.iter_mut().skip(column).take(width).enumerate() {
            let is_right_half = at > 0;
            *cell = Cell { letter: if is_right_half { ' ' } else { letter }, marks: None, look, is_right_half };
        }
        self.wraps = column + width >= self.columns;
        self.cursor.column = (column + width).min(self.columns - 1);
    }

    /// Puts an accent on the letter before the cursor.
    fn mark(&mut self, mark: char) {
        let at = if self.wraps { self.cursor.column } else { self.cursor.column.saturating_sub(1) };
        let Some(line) = self.lines.get_mut(self.cursor.row) else { return };
        let at = if line.get(at).is_some_and(|cell| cell.is_right_half) { at.saturating_sub(1) } else { at };
        // More than a few are an attack and not a language.
        if let Some(cell) = line.get_mut(at)
            && cell.marks.as_deref().map_or(0, str::len) < 32
        {
            cell.marks = Some(format!("{}{mark}", cell.marks.as_deref().unwrap_or_default()).into());
        }
    }

    /// A wide letter that loses one half loses the other one too.
    fn tear(&mut self, row: usize, column: usize) {
        let Some(line) = self.lines.get_mut(row) else { return };
        if column > 0 && line.get(column).is_some_and(|cell| cell.is_right_half) {
            for cell in &mut line[column - 1..=column] {
                *cell = Cell::blank(cell.look);
            }
        }
    }

    pub(super) fn go_to(&mut self, column: usize, row: usize) {
        self.cursor = Cursor { column: column.min(self.columns - 1), row: row.min(self.rows - 1) };
        self.wraps = false;
    }

    /// Moves by so many places, and stops at the edges.
    pub(super) fn go_by(&mut self, columns: isize, rows: isize) {
        let Cursor { column, row } = self.cursor;
        self.go_to(column.saturating_add_signed(columns), row.saturating_add_signed(rows));
    }

    pub(super) fn line_feed(&mut self) {
        self.wraps = false;
        if self.cursor.row == self.region.1 {
            self.scroll(1);
        } else if self.cursor.row + 1 < self.rows {
            self.cursor.row += 1;
        }
    }

    /// One line up, and at the top everything moves down.
    pub(super) fn reverse_line_feed(&mut self) {
        self.wraps = false;
        if self.cursor.row == self.region.0 {
            self.scroll(-1);
        } else {
            self.cursor.row = self.cursor.row.saturating_sub(1);
        }
    }

    pub(super) fn set_region(&mut self, first: usize, last: usize) {
        let last = last.min(self.rows - 1);
        self.region = if first < last { (first, last) } else { (0, self.rows - 1) };
        self.go_to(0, 0);
    }

    /// Moves the lines of the region up, or down for a negative number.
    pub(super) fn scroll(&mut self, by: isize) {
        self.move_lines(self.region.0, by);
    }

    /// Takes lines out at the cursor, or puts empty ones in for a negative number.
    pub(super) fn remove_lines(&mut self, count: isize) {
        if (self.region.0..=self.region.1).contains(&self.cursor.row) {
            self.move_lines(self.cursor.row, count);
            self.wraps = false;
        }
    }

    fn move_lines(&mut self, first: usize, by: isize) {
        let last = self.region.1;
        let blank = vec![Cell::blank(self.look); self.columns];
        for _ in 0..by.unsigned_abs().min(last + 1 - first) {
            if by > 0 {
                let Some(line) = self.lines.remove(first) else { return };
                self.lines.insert(last, blank.clone());
                // Only what leaves the whole screen at the top is worth to come back to.
                if first == 0 && self.behind.is_none() {
                    self.keep(line);
                }
            } else {
                self.lines.remove(last);
                self.lines.insert(first, blank.clone());
            }
        }
    }

    fn keep(&mut self, line: Line) {
        if self.history.len() >= MOST_HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(line);
    }

    pub(super) fn clear_line(&mut self, part: Clear) {
        let column = self.cursor.column;
        let range = match part {
            Clear::After => column..self.columns,
            Clear::Before => 0..column + 1,
            Clear::All => 0..self.columns,
        };
        self.erase(range.start, range.len());
    }

    pub(super) fn clear_screen(&mut self, part: Clear) {
        let (row, blank) = (self.cursor.row, Cell::blank(self.look));
        if part != Clear::All {
            self.clear_line(part);
        }
        for (at, line) in self.lines.iter_mut().enumerate() {
            let is_in = match part {
                Clear::After => at > row,
                Clear::Before => at < row,
                Clear::All => true,
            };
            if is_in {
                line.fill(blank.clone());
            }
        }
    }

    pub(super) fn clear_history(&mut self) {
        self.history.clear();
    }

    /// Empties `count` places of the cursor's line. Nothing moves.
    pub(super) fn erase(&mut self, column: usize, count: usize) {
        let (row, blank) = (self.cursor.row, Cell::blank(self.look));
        self.tear(row, column);
        self.tear(row, column.saturating_add(count));
        if let Some(line) = self.lines.get_mut(row) {
            line.iter_mut().skip(column).take(count).for_each(|cell| *cell = blank.clone());
        }
        self.wraps = false;
    }

    /// Takes places out at the cursor, or puts empty ones in for a negative number. The rest of the line moves.
    pub(super) fn remove_places(&mut self, count: isize) {
        let (Cursor { column, row }, blank) = (self.cursor, Cell::blank(self.look));
        self.tear(row, column);
        let Some(line) = self.lines.get_mut(row) else { return };
        let size = line.len();
        let number = count.unsigned_abs().min(size - column);
        if count > 0 {
            line.drain(column..column + number);
            line.resize(size, blank);
        } else {
            line.splice(column..column, std::iter::repeat_n(blank, number));
            line.truncate(size);
        }
        self.wraps = false;
    }

    /// Shows an empty screen for a program such as an editor, or the normal one again.
    pub(super) fn show_other(&mut self, is_other: bool) {
        match (is_other, self.behind.take()) {
            (true, None) => {
                let blank = std::iter::repeat_n(vec![Cell::blank(Look::default()); self.columns], self.rows);
                self.behind = Some((std::mem::replace(&mut self.lines, blank.collect()), self.cursor));
            }
            (false, Some((lines, cursor))) => {
                self.lines = lines;
                // The size may be another one by now.
                self.fill();
                self.go_to(cursor.column, cursor.row);
            }
            (_, behind) => self.behind = behind,
        }
        self.region = (0, self.rows - 1);
    }
}

/// How many places a letter takes: none for a mark on the letter before it, and two for the wide letters of
/// East Asia and for pictures.
fn width(letter: char) -> usize {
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

#[cfg(test)]
#[path = "../../tests/unit/terminal/screen.rs"]
mod tests;
