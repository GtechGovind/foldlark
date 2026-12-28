//! One line of a `.gitignore` file.

/// Small and capital letters are the same, as Windows itself has it.
pub struct Pattern {
    /// The line starts with `!`: what fits is not ignored after all.
    pub is_exception: bool,
    only_folders: bool,
    /// It is about the whole path, and not only about the name.
    is_path: bool,
    text: Text,
}

enum Text {
    /// Without any wildcard.
    Plain(Vec<u8>),
    /// Such as `*.log`.
    Ending(Vec<u8>),
    Steps(Vec<Step>),
}

/// The first and the last of some bytes.
type Between = (u8, u8);

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Byte(u8),
    /// `?`: anything but `/`.
    Any,
    /// `[a-z]`, and whether everything else is meant.
    Set(Vec<Between>, bool),
    /// `*`: any number of bytes without `/`.
    Many,
    /// `**/`: any number of folders, also none.
    Folders,
    /// `/**` at the end: everything inside.
    Rest,
}

impl Pattern {
    /// `None` for an empty line, a comment and a pattern that can never fit.
    pub fn new(line: &str) -> Option<Self> {
        let mut text = without_last_spaces(line);
        if text.starts_with('#') {
            return None;
        }
        let is_exception = text.starts_with('!');
        text = text.strip_prefix('!').unwrap_or(text);
        let only_folders = text.ends_with('/');
        text = text.strip_suffix('/').unwrap_or(text);
        // A slash anywhere but at the end ties the pattern to its folder.
        let is_path = text.contains('/');
        let text = text.strip_prefix('/').unwrap_or(text).as_bytes();
        if text.is_empty() {
            return None;
        }
        let is_plain = |text: &[u8]| !text.iter().any(|byte| b"*?[\\".contains(byte));
        let text = match text {
            plain if is_plain(plain) => Text::Plain(plain.into()),
            [b'*', ending @ ..] if !is_path && is_plain(ending) => Text::Ending(ending.into()),
            other => Text::Steps(steps(other)?),
        };
        Some(Self { is_exception, only_folders, is_path, text })
    }

    /// `path` starts at the folder of the file that holds this line.
    pub fn fits(&self, path: &[u8], is_folder: bool) -> bool {
        if self.only_folders && !is_folder {
            return false;
        }
        let name = path.rsplit(|byte| *byte == b'/').next().unwrap_or_default();
        let path = if self.is_path { path } else { name };
        match &self.text {
            Text::Plain(plain) => path.eq_ignore_ascii_case(plain),
            Text::Ending(ending) => {
                path.len().checked_sub(ending.len()).is_some_and(|at| path[at..].eq_ignore_ascii_case(ending))
            }
            Text::Steps(steps) => fits(steps, path),
        }
    }
}

/// Spaces at the end do not count, unless a `\` stands before them.
fn without_last_spaces(line: &str) -> &str {
    let mut text = line.trim_end_matches('\r');
    while let Some(shorter) = text.strip_suffix(' ') {
        let slashes = shorter.len() - shorter.trim_end_matches('\\').len();
        if slashes % 2 == 1 {
            break;
        }
        text = shorter;
    }
    text
}

fn steps(text: &[u8]) -> Option<Vec<Step>> {
    let mut steps = Vec::new();
    let mut at = 0;
    while let Some(&byte) = text.get(at) {
        at += 1;
        steps.push(match byte {
            b'*' => {
                let stars = 1 + text[at..].iter().take_while(|byte| **byte == b'*').count();
                let is_first = at == 1 || text[at - 2] == b'/';
                at += stars - 1;
                match text.get(at) {
                    Some(b'/') if stars == 2 && is_first => {
                        at += 1;
                        Step::Folders
                    }
                    None if stars == 2 && is_first && at > 2 => Step::Rest,
                    _ => Step::Many,
                }
            }
            b'?' => Step::Any,
            b'[' => set(text, &mut at)?,
            b'\\' => {
                at += 1;
                Step::Byte(small(*text.get(at - 1)?))
            }
            byte => Step::Byte(small(byte)),
        });
    }
    Some(steps)
}

/// Reads up to the closing `]`. `None` when there is none.
fn set(text: &[u8], at: &mut usize) -> Option<Step> {
    const NAMED: [(&[u8], &[Between]); 7] = [
        (b"[:alnum:]", &[(b'0', b'9'), (b'a', b'z')]),
        (b"[:alpha:]", &[(b'a', b'z')]),
        (b"[:digit:]", &[(b'0', b'9')]),
        (b"[:lower:]", &[(b'a', b'z')]),
        (b"[:upper:]", &[(b'a', b'z')]),
        (b"[:space:]", &[(b'\t', b'\r'), (b' ', b' ')]),
        (b"[:xdigit:]", &[(b'0', b'9'), (b'a', b'f')]),
    ];
    let is_other = matches!(text.get(*at), Some(b'!' | b'^'));
    *at += usize::from(is_other);
    let begin = *at;
    let mut parts = Vec::new();
    loop {
        let mut byte = *text.get(*at)?;
        // A `]` right at the start means itself.
        if byte == b']' && *at > begin {
            *at += 1;
            return Some(Step::Set(parts, is_other));
        }
        if let Some((name, own)) = NAMED.iter().find(|(name, _)| text[*at..].starts_with(name)) {
            parts.extend(*own);
            *at += name.len();
            continue;
        }
        *at += 1;
        if byte == b'\\' {
            byte = *text.get(*at)?;
            *at += 1;
        }
        let mut last = byte;
        if text.get(*at) == Some(&b'-') && text.get(*at + 1).is_some_and(|next| *next != b']') {
            last = text[*at + 1];
            *at += 2;
            if last == b'\\' {
                last = *text.get(*at)?;
                *at += 1;
            }
        }
        parts.push((byte, last));
    }
}

/// Follows all ways through the steps at the same time, so that no pattern can take very long.
fn fits(steps: &[Step], path: &[u8]) -> bool {
    let mut now = vec![false; steps.len() + 1];
    let mut next = now.clone();
    enter(steps, &mut now, 0);
    for &byte in path {
        next.fill(false);
        for (at, step) in steps.iter().enumerate().filter(|(at, _)| now[*at]) {
            let goes_on = match step {
                Step::Byte(own) => *own == small(byte),
                Step::Any => byte != b'/',
                Step::Set(parts, is_other) => byte != b'/' && has(parts, byte) != *is_other,
                Step::Many => {
                    next[at] |= byte != b'/';
                    next[at]
                }
                // Only a whole folder may be skipped, so the next step begins behind a slash.
                Step::Folders => {
                    next[at] = true;
                    byte == b'/'
                }
                Step::Rest => {
                    next[at] = true;
                    true
                }
            };
            if goes_on {
                enter(steps, &mut next, at + 1);
            }
        }
        std::mem::swap(&mut now, &mut next);
    }
    now[steps.len()]
}

/// Comes to a step, and also to the one behind it when this one may stand for nothing.
fn enter(steps: &[Step], ways: &mut [bool], mut at: usize) {
    ways[at] = true;
    while matches!(steps.get(at), Some(Step::Many | Step::Folders)) {
        at += 1;
        ways[at] = true;
    }
}

fn has(parts: &[Between], byte: u8) -> bool {
    parts.iter().any(|(first, last)| {
        (*first..=*last).contains(&byte)
            || (*first..=*last).contains(&small(byte))
            || (*first..=*last).contains(&byte.to_ascii_uppercase())
    })
}

fn small(byte: u8) -> u8 {
    byte.to_ascii_lowercase()
}
