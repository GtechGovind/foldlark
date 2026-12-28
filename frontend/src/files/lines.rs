//! Which rows are on which line of the list.
//!
//! All lines have the same height, so a folder of any size scrolls at the same speed. A group adds a
//! line for its title. Icons are higher than a title, so among titles a row of icons takes several lines.

use std::ops::Range;

use backend_core::items::Group;

use super::FolderView;

/// What one line shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    /// The title of this group.
    Title(usize),
    /// `above` counts the lines of the same items over this one.
    Items { rows: Range<usize>, above: usize },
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
        let (across, high) = (self.in_a_row(), self.lines_in_row());
        let title = self.title_lines();
        let whole = self.rows.groups.is_empty().then_some(self.rows.visible.len());
        let counts = self.rows.groups.iter().map(Group::rows).chain(whole);
        let (mut line, mut row) = (0, 0);
        counts.map(move |count| {
            let lines = title + count.div_ceil(across) * high;
            let part = Part { first_line: line, lines, rows: row..row + count };
            (line, row) = (line + lines, part.rows.end);
            part
        })
    }

    /// Lines above the items of a group.
    fn title_lines(&self) -> usize {
        usize::from(!self.rows.groups.is_empty())
    }

    pub(super) fn line_count(&self) -> usize {
        self.parts().last().map_or(0, |part| part.first_line + part.lines)
    }

    pub(super) fn line(&self, at: usize) -> Option<Line> {
        let (group, part) = self.parts().enumerate().find(|(_, part)| at < part.first_line + part.lines)?;
        let Some(below) = (at - part.first_line).checked_sub(self.title_lines()) else {
            return Some(Line::Title(group));
        };
        let (across, high) = (self.in_a_row(), self.lines_in_row());
        let start = part.rows.start + below / high * across;
        Some(Line::Items { rows: start..(start + across).min(part.rows.end), above: below % high })
    }

    /// The first line of this row.
    pub(super) fn line_of(&self, row: usize) -> usize {
        let part = self.parts().find(|part| row < part.rows.end);
        part.map_or(0, |part| {
            let before = (row - part.rows.start) / self.in_a_row();
            part.first_line + self.title_lines() + before * self.lines_in_row()
        })
    }

    /// The items on this line, or below it when this is a title.
    pub(super) fn rows_from(&self, line: usize) -> Range<usize> {
        match self.line(line) {
            Some(Line::Items { rows, .. }) => rows,
            Some(Line::Title(group)) => {
                // Folded groups have none.
                let below = self.parts().skip(group).find(|part| !part.rows.is_empty());
                below.map_or(0..0, |part| part.rows.start..(part.rows.start + self.in_a_row()).min(part.rows.end))
            }
            None => 0..0,
        }
    }

    /// The closest line with items above or below this title.
    fn past_title(&self, group: usize, up: bool) -> Option<usize> {
        let has_items = |part: &Part| !part.rows.is_empty();
        if up {
            self.parts().take(group).filter(has_items).last().map(|part| part.first_line + part.lines - 1)
        } else {
            self.parts().skip(group).find(has_items).map(|part| part.first_line + self.title_lines())
        }
    }

    /// The row this many rows of items above or below, in the same column where it has one.
    pub(super) fn row_beside(&self, row: usize, steps: isize) -> usize {
        let from = self.line_of(row);
        let own = self.rows_from(from);
        let lines = steps * self.lines_in_row() as isize;
        let mut to = from.saturating_add_signed(lines).min(self.line_count().saturating_sub(1));
        if let Some(Line::Title(group)) = self.line(to) {
            to = self.past_title(group, steps < 0).unwrap_or(from);
        }
        let rows = self.rows_from(to);
        if rows == own || rows.is_empty() { row } else { rows.start + (row - own.start).min(rows.len() - 1) }
    }
}
