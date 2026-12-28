//! Looks for words or a pattern in text, and picks the line to show.

use backend_core::search::{Inside, MatchLine};
use memchr::{memchr_iter, memrchr};
use regex::bytes::{Regex, RegexBuilder};

/// Letters of a long line that are kept.
const SHOWN: usize = 200;
/// Of those, how many come before the match.
const BEFORE: usize = 40;
const LARGEST_PATTERN: usize = 1 << 20;

/// What every file is searched for.
pub struct Wanted {
    /// The rarest first, which is most likely the longest. All must be there.
    parts: Vec<Regex>,
}

impl Wanted {
    /// Capitals do not matter. An error when a pattern makes no sense.
    pub fn new(inside: &Inside) -> Result<Self, &'static str> {
        let mut parts = match inside {
            Inside::Words(words) => words.iter().map(|word| regex::escape(word)).collect(),
            Inside::Pattern(pattern) => vec![pattern.clone()],
        };
        parts.sort_by_key(|part| std::cmp::Reverse(part.len()));
        let build = |part: &String| {
            RegexBuilder::new(part)
                .case_insensitive(true)
                .multi_line(true)
                .crlf(true)
                .size_limit(LARGEST_PATTERN)
                .build()
        };
        let parts: Result<Vec<_>, _> = parts.iter().map(build).collect();
        Ok(Self { parts: parts.map_err(|_| "bad_pattern")? })
    }

    /// The whole text at once.
    pub fn find(&self, text: &[u8]) -> Option<MatchLine> {
        let mut look = Look::new(self);
        look.feed(text);
        look.finish()
    }

    /// Where `line` matches, in order and apart from each other.
    fn marks(&self, line: &str) -> Vec<(usize, usize)> {
        let found = self.parts.iter().flat_map(|part| part.find_iter(line.as_bytes()));
        let is_whole =
            |(from, to): &(usize, usize)| from < to && line.is_char_boundary(*from) && line.is_char_boundary(*to);
        let mut marks: Vec<_> = found.map(|found| (found.start(), found.end())).filter(is_whole).collect();
        marks.sort_unstable();
        marks.dedup_by(|next, before| {
            let touches = next.0 <= before.1;
            before.1 = if touches { before.1.max(next.1) } else { before.1 };
            touches
        });
        marks
    }
}

/// One file being looked through, some lines at a time.
pub struct Look<'a> {
    wanted: &'a Wanted,
    seen: Vec<bool>,
    /// Lines in what was fed so far.
    lines: u32,
    /// The first line with the rarest word.
    first: Option<MatchLine>,
    /// The first line with every word. Nothing is better.
    best: Option<MatchLine>,
}

impl<'a> Look<'a> {
    pub fn new(wanted: &'a Wanted) -> Self {
        Self { wanted, seen: vec![false; wanted.parts.len()], lines: 0, first: None, best: None }
    }

    /// Whole lines in UTF-8. True when nothing after them can matter.
    pub fn feed(&mut self, text: &[u8]) -> bool {
        for (seen, part) in self.seen.iter_mut().zip(&self.wanted.parts).skip(1) {
            *seen = *seen || part.is_match(text);
        }
        if let Some((rarest, others)) = self.wanted.parts.split_first() {
            let mut from = 0;
            while let Some(found) = text.get(from..).and_then(|_| rarest.find_at(text, from)) {
                self.seen[0] = true;
                let start = memrchr(b'\n', &text[..found.start()]).map_or(0, |end| end + 1);
                let end = memchr::memchr(b'\n', &text[found.start()..]).map_or(text.len(), |end| found.start() + end);
                let line = &text[start..end];
                let has_all = others.iter().all(|part| part.is_match(line));
                if has_all || self.first.is_none() {
                    let number = self.lines + count_lines(&text[..start]) + 1;
                    let line = self.show(line, found.start() - start, number);
                    *(if has_all { &mut self.best } else { &mut self.first }) = Some(line);
                    if has_all {
                        return true;
                    }
                }
                from = end + 1;
            }
        }
        self.lines += count_lines(text);
        false
    }

    /// The line to show when everything was there.
    pub fn finish(self) -> Option<MatchLine> {
        let has_all = !self.seen.is_empty() && self.seen.iter().all(|seen| *seen);
        self.best.or(self.first.filter(|_| has_all))
    }

    /// The part of a line around the match, fit to be drawn in one row.
    fn show(&self, line: &[u8], found: usize, number: u32) -> MatchLine {
        let before = String::from_utf8_lossy(&line[..found]);
        let before = before.trim_start();
        let skipped = before.chars().count().saturating_sub(BEFORE);
        let mut text = String::new();
        if skipped > 0 {
            text.push('…');
        }
        // Enough bytes for every letter that is kept.
        let rest = &line[found..line.len().min(found + SHOWN * 4)];
        let letters = before.chars().skip(skipped).chain(String::from_utf8_lossy(rest).chars().collect::<Vec<_>>());
        text.extend(letters.take(SHOWN).map(|letter| if letter.is_control() { ' ' } else { letter }));
        text.truncate(text.trim_end().len());
        let marks = self.wanted.marks(&text);
        MatchLine { number: Some(number), text, marks }
    }
}

fn count_lines(text: &[u8]) -> u32 {
    u32::try_from(memchr_iter(b'\n', text).count()).unwrap_or(u32::MAX)
}

#[cfg(test)]
#[path = "../tests/unit/look.rs"]
mod tests;
