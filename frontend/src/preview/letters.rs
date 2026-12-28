//! The letters of the pages, and which of them are selected.

use std::ops::Range;

use backend_engine::media::Line;
use gpui::SharedString;

/// A page, a line of it, and a letter of that. In the order of reading.
pub type Place = (usize, usize, usize);
/// The same without the page.
pub type InPage = (usize, usize);

/// Two pieces belong to the same row when they share this part of their height.
const SAME_ROW: f32 = 0.5;
/// Letters that a screen reader gets of one page.
const SPOKEN: usize = 20_000;

/// The text of one page.
pub struct Letters {
    pub lines: Vec<Line>,
    /// All of it, to be read aloud.
    pub spoken: SharedString,
}

impl Letters {
    pub fn new(lines: Vec<Line>) -> Self {
        let mut letters = Self { lines, spoken: SharedString::default() };
        letters.spoken = letters.text_between((0, 0), None).chars().take(SPOKEN).collect::<String>().into();
        letters
    }

    fn count(&self, line: usize) -> usize {
        self.lines.get(line).map_or(0, |line| line.edges.len().saturating_sub(1))
    }

    /// Where a letter begins that is nearest to a point. `shape` is the height of the page as a part of its width.
    pub fn nearest(&self, x: f32, y: f32, shape: f32) -> Option<InPage> {
        let away = |line: &Line| {
            let (left, right) = (line.edges.first().copied()?, line.edges.last().copied()?);
            let beside = (left - x).max(x - right).max(0.);
            let above = (line.top - y).max(y - line.bottom).max(0.) * shape;
            // Beside a line is nearer than above one, as in every other text.
            Some(above * 8. + beside)
        };
        let lines = self.lines.iter().enumerate().filter_map(|(at, line)| Some((at, away(line)?)));
        let (at, _) = lines.min_by(|(_, one), (_, other)| one.total_cmp(other))?;
        let edges = &self.lines[at].edges;
        let letter = edges.windows(2).take_while(|edges| (edges[0] + edges[1]) / 2. <= x).count();
        Some((at, letter))
    }

    /// The word at a place.
    pub fn word(&self, line: usize, letter: usize) -> Range<usize> {
        let Some(found) = self.lines.get(line) else { return 0..0 };
        let is_word: Vec<bool> = found.text.chars().map(|letter| letter.is_alphanumeric() || letter == '_').collect();
        let is_in_word = |letter: usize| is_word.get(letter).copied().unwrap_or(false);
        // A place lies between two letters, so the word may be on either side.
        let letter = if is_in_word(letter) { letter } else { letter.saturating_sub(1).min(is_word.len()) };
        if !is_in_word(letter) {
            return letter..(letter + 1).min(is_word.len());
        }
        let from = is_word[..letter].iter().rposition(|is| !is).map_or(0, |before| before + 1);
        let to = is_word[letter..].iter().position(|is| !is).map_or(is_word.len(), |after| letter + after);
        from..to
    }

    /// Which letters of a line lie between two places of this page. The end may be open.
    pub fn part(&self, line: usize, from: InPage, to: Option<InPage>) -> Range<usize> {
        let count = self.count(line);
        let start = match line.cmp(&from.0) {
            std::cmp::Ordering::Less => count,
            std::cmp::Ordering::Equal => from.1.min(count),
            std::cmp::Ordering::Greater => 0,
        };
        let end = match to {
            Some((last, _)) if line > last => 0,
            Some((last, letter)) if line == last => letter.min(count),
            _ => count,
        };
        start..end.max(start)
    }

    /// The text from a place to another. Pieces beside each other stay in one row.
    pub fn text_between(&self, from: InPage, to: Option<InPage>) -> String {
        let mut text = String::new();
        let mut before: Option<&Line> = None;
        for (at, line) in self.lines.iter().enumerate() {
            let part = self.part(at, from, to);
            if part.is_empty() {
                continue;
            }
            if let Some(before) = before {
                text.push(if is_beside(before, line) { ' ' } else { '\n' });
            }
            text.extend(line.text.chars().skip(part.start).take(part.len()));
            before = Some(line);
        }
        text
    }
}

fn is_beside(before: &Line, line: &Line) -> bool {
    let shared = before.bottom.min(line.bottom) - before.top.max(line.top);
    let lower = (before.bottom - before.top).min(line.bottom - line.top);
    shared > lower * SAME_ROW && line.edges.first() >= before.edges.first()
}

/// What the user has marked: where they began, and where they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub from: Place,
    pub to: Place,
}

impl Selection {
    /// Everything, whatever is on the pages.
    pub fn all(pages: usize) -> Self {
        Self { from: (0, 0, 0), to: (pages.saturating_sub(1), usize::MAX, usize::MAX) }
    }

    pub fn is_empty(self) -> bool {
        self.from == self.to
    }

    pub fn first(self) -> Place {
        self.from.min(self.to)
    }

    pub fn last(self) -> Place {
        self.from.max(self.to)
    }

    pub fn pages(self) -> std::ops::RangeInclusive<usize> {
        self.first().0..=self.last().0
    }

    /// The part of it on one page.
    pub fn on(self, page: usize) -> Option<(InPage, Option<InPage>)> {
        if self.is_empty() || !self.pages().contains(&page) {
            return None;
        }
        let (first, last) = (self.first(), self.last());
        let from = if page == first.0 { (first.1, first.2) } else { (0, 0) };
        Some((from, (page == last.0).then_some((last.1, last.2))))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/preview/letters.rs"]
mod tests;
