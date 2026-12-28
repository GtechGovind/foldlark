//! Tables that are written as text, such as CSV files.

/// Enough for looking. The rest is left out.
const MAX_ROWS: usize = 50_000;
const MAX_COLUMNS: usize = 500;
/// Letters of one cell.
const MAX_CELL: usize = 2_000;
/// Rows that decide what stands between the cells.
const SAMPLE: usize = 20;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    pub rows: Vec<Vec<String>>,
    /// Cells in the longest row.
    pub columns: usize,
    /// Something was left out, because it is too large.
    pub is_cut: bool,
}

impl Table {
    /// Cells in quotes may hold anything, also line ends. A missing quote at the end does not matter.
    pub fn read(text: &str) -> Self {
        let separator = separator(text);
        let mut table = Self::default();
        for row in Rows::new(text, separator) {
            if table.rows.len() == MAX_ROWS {
                table.is_cut = true;
                break;
            }
            table.is_cut |= row.is_cut;
            table.columns = table.columns.max(row.cells.len());
            table.rows.push(row.cells);
        }
        table
    }
}

/// The sign that cuts most rows into the same number of cells, more than one.
fn separator(text: &str) -> char {
    let score = |separator: char| {
        let counts: Vec<_> = Rows::new(text, separator).take(SAMPLE).map(|row| row.cells.len()).collect();
        let first = counts.first().copied().unwrap_or(0);
        let same = counts.iter().filter(|count| **count == first).count();
        if first < 2 { (0, 0) } else { (same, first) }
    };
    // The last of equal ones wins, so the usual one stands there.
    ['|', '\t', ';', ','].into_iter().max_by_key(|separator| score(*separator)).unwrap_or(',')
}

struct Rows<'a> {
    letters: std::iter::Peekable<std::str::Chars<'a>>,
    separator: char,
}

struct Row {
    cells: Vec<String>,
    is_cut: bool,
}

impl<'a> Rows<'a> {
    fn new(text: &'a str, separator: char) -> Self {
        Self { letters: text.chars().peekable(), separator }
    }
}

impl Iterator for Rows<'_> {
    type Item = Row;

    fn next(&mut self) -> Option<Row> {
        self.letters.peek()?;
        let mut row = Row { cells: Vec::new(), is_cut: false };
        let (mut cell, mut size, mut is_quoted, mut goes_on) = (String::new(), 0, false, true);
        while goes_on {
            let letter = self.letters.next();
            let is_end = match letter {
                // Two quotes stand for one.
                Some('"') if is_quoted && self.letters.next_if_eq(&'"').is_some() => false,
                Some('"') if is_quoted => {
                    is_quoted = false;
                    continue;
                }
                Some('"') if cell.is_empty() => {
                    is_quoted = true;
                    continue;
                }
                Some('\r') if !is_quoted && self.letters.peek() == Some(&'\n') => continue,
                Some('\n') | None if !is_quoted || letter.is_none() => {
                    goes_on = false;
                    true
                }
                Some(letter) => letter == self.separator && !is_quoted,
                None => true,
            };
            if !is_end {
                size += 1;
                if size <= MAX_CELL {
                    cell.extend(letter);
                }
                continue;
            }
            row.is_cut |= size > MAX_CELL || row.cells.len() >= MAX_COLUMNS;
            if row.cells.len() < MAX_COLUMNS {
                row.cells.push(std::mem::take(&mut cell));
            }
            (cell, size) = (String::new(), 0);
        }
        Some(row)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/preview/table.rs"]
mod tests;
