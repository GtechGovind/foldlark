//! Which rows are on which line of the list.
//!
//! All lines have the same height, so a folder of any size scrolls at the same speed. A group adds a
//! line for its title. Among icons it starts a new line instead, with its title at the left.

use std::ops::Range;

use super::FolderView;

/// Room for the titles beside the icons.
pub const GUTTER: f32 = 132.;

/// What one line shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    /// The title of this group.
    Title(usize),
    Items(Range<usize>),
}

/// Where one group lies.
struct Part {
    first_line: usize,
    lines: usize,
    rows: Range<usize>,
}

impl FolderView {
    /// Every group, or the whole folder as one part without a title.
    fn parts(&self) -> impl Iterator<Item = Part> {
        let across = self.in_a_row();
        let title = self.title_lines();
        let whole = self.rows.groups.is_empty().then_some(self.rows.visible.len());
        let counts = self.rows.groups.iter().map(|group| group.items).chain(whole);
        let (mut line, mut row) = (0, 0);
        counts.map(move |count| {
            let part = Part { first_line: line, lines: title + count.div_ceil(across), rows: row..row + count };
            (line, row) = (line + part.lines, part.rows.end);
            part
        })
    }

    /// Lines above the items of a group.
    fn title_lines(&self) -> usize {
        usize::from(self.icons.is_none() && !self.rows.groups.is_empty())
    }

    /// Room at the left of the icons, for the titles.
    pub(super) fn gutter(&self) -> f32 {
        if self.icons.is_some() && !self.rows.groups.is_empty() { GUTTER } else { 0. }
    }

    pub(super) fn line_count(&self) -> usize {
        self.parts().last().map_or(0, |part| part.first_line + part.lines)
    }

    pub(super) fn line(&self, at: usize) -> Option<Line> {
        let (group, part) = self.parts().enumerate().find(|(_, part)| at < part.first_line + part.lines)?;
        let Some(below) = (at - part.first_line).checked_sub(self.title_lines()) else {
            return Some(Line::Title(group));
        };
        let start = part.rows.start + below * self.in_a_row();
        Some(Line::Items(start..(start + self.in_a_row()).min(part.rows.end)))
    }

    /// The group whose first icons are on this line.
    pub(super) fn group_beside(&self, at: usize) -> Option<usize> {
        if self.gutter() == 0. {
            return None;
        }
        self.parts().position(|part| part.first_line == at)
    }

    pub(super) fn line_of(&self, row: usize) -> usize {
        let part = self.parts().find(|part| row < part.rows.end);
        part.map_or(0, |part| part.first_line + self.title_lines() + (row - part.rows.start) / self.in_a_row())
    }

    /// The items on this line, or on the next one when this is a title.
    pub(super) fn rows_from(&self, line: usize) -> Range<usize> {
        match self.line(line) {
            Some(Line::Items(rows)) => rows,
            Some(Line::Title(_)) => match self.line(line + 1) {
                Some(Line::Items(rows)) => rows,
                _ => 0..0,
            },
            None => 0..0,
        }
    }

    /// The row this many lines above or below, in the same column where it has one.
    pub(super) fn row_beside(&self, row: usize, lines: isize) -> usize {
        let from = self.line_of(row);
        let column = row - self.rows_from(from).start;
        let mut to = from.saturating_add_signed(lines).min(self.line_count().saturating_sub(1));
        if let Some(Line::Title(_)) = self.line(to) {
            to = if lines < 0 && to > 0 { to - 1 } else { to + 1 };
        }
        let rows = self.rows_from(to);
        if to == from || rows.is_empty() { row } else { rows.start + column.min(rows.len() - 1) }
    }
}
