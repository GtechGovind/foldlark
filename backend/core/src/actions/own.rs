//! Commands that people add themselves, for the menu and Ctrl K.
//!
//! The names of files are never read as part of a command. Each one is handed over as an argument of its own, and
//! programs that would read their arguments as a command do not get any.

use std::{ffi::OsString, path::Path};

use serde::{Deserialize, Serialize};

use crate::items::ItemPath;

/// All selected items, each as an argument of its own.
pub const ITEMS: &str = "{items}";
/// One item. The program starts once for each of them.
pub const ITEM: &str = "{item}";
/// The open folder.
pub const FOLDER: &str = "{folder}";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnCommand {
    pub name: String,
    /// A path, or a name that Windows finds.
    pub program: String,
    /// Words with spaces between them, and quotes around a word with spaces.
    pub arguments: String,
}

/// Why a command cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandProblem {
    NoName,
    NoProgram,
    /// A quote that does not end.
    OpenQuote,
    /// `{items}` together with something else, or together with `{item}`.
    ItemsNotAlone,
    /// The program would read a file name as part of a command.
    WouldRunNames,
}

impl CommandProblem {
    pub fn code(self) -> &'static str {
        match self {
            Self::NoName => "no_name",
            Self::NoProgram => "no_program",
            Self::OpenQuote => "open_quote",
            Self::ItemsNotAlone => "items_not_alone",
            Self::WouldRunNames => "would_run_names",
        }
    }
}

impl OwnCommand {
    pub fn problem(&self) -> Option<CommandProblem> {
        if self.name.trim().is_empty() {
            return Some(CommandProblem::NoName);
        }
        if self.program.trim().is_empty() {
            return Some(CommandProblem::NoProgram);
        }
        self.words().err()
    }

    /// Whether something must be selected first.
    pub fn needs_items(&self) -> bool {
        self.arguments.contains(ITEMS) || self.arguments.contains(ITEM)
    }

    /// The arguments of each start of the program.
    pub fn starts(&self, items: &[ItemPath], folder: &Path) -> Result<Vec<Vec<OsString>>, CommandProblem> {
        let words = self.words()?;
        let fill = |item: Option<&ItemPath>| {
            let mut arguments = Vec::with_capacity(words.len());
            for word in &words {
                if word == ITEMS {
                    arguments.extend(items.iter().map(|item| item.clone().into_os_string()));
                } else {
                    arguments.push(filled(word, item.map(ItemPath::as_path), folder));
                }
            }
            arguments
        };
        let each = words.iter().any(|word| word.contains(ITEM));
        Ok(if each { items.iter().map(|item| fill(Some(item))).collect() } else { vec![fill(None)] })
    }

    fn words(&self) -> Result<Vec<String>, CommandProblem> {
        let words = split(&self.arguments).ok_or(CommandProblem::OpenQuote)?;
        let has_items = words.iter().any(|word| word.contains(ITEMS));
        if has_items && words.iter().any(|word| (word.contains(ITEMS) && word != ITEMS) || word.contains(ITEM)) {
            return Err(CommandProblem::ItemsNotAlone);
        }
        if would_run_names(&self.program, &words) { Err(CommandProblem::WouldRunNames) } else { Ok(words) }
    }
}

/// `None` when a quote does not end.
fn split(text: &str) -> Option<Vec<String>> {
    let (mut words, mut word, mut is_quoted) = (Vec::new(), None::<String>, false);
    for sign in text.chars() {
        match sign {
            '"' => {
                is_quoted = !is_quoted;
                word.get_or_insert_default();
            }
            sign if sign.is_whitespace() && !is_quoted => words.extend(word.take()),
            sign => word.get_or_insert_default().push(sign),
        }
    }
    words.extend(word);
    (!is_quoted).then_some(words)
}

/// Puts the paths in. What is inside a path is never looked at again.
fn filled(word: &str, item: Option<&Path>, folder: &Path) -> OsString {
    let mut text = OsString::new();
    let mut rest = word;
    loop {
        let next = [(ITEM, item), (FOLDER, Some(folder))]
            .into_iter()
            .filter_map(|(mark, path)| Some((rest.find(mark)?, mark, path?)))
            .min_by_key(|(at, ..)| *at);
        let Some((at, mark, path)) = next else { break };
        text.push(&rest[..at]);
        text.push(path);
        rest = &rest[at + mark.len()..];
    }
    text.push(rest);
    text
}

/// A file may be called `a & del b.txt`. Command lines would run the second half of it.
fn would_run_names(program: &str, words: &[String]) -> bool {
    let has_path = |word: &String| [ITEMS, ITEM, FOLDER].iter().any(|mark| word.contains(mark));
    let Some(first) = words.iter().position(has_path) else { return false };
    let is = |word: &String, names: &[&str]| names.iter().any(|name| word.eq_ignore_ascii_case(name));
    let before = |names: &[&str]| words[..first].iter().any(|word| is(word, names));
    // After these, many programs take the next word as a command: shells, Python and Perl among them.
    let is_code =
        words.windows(2).any(|pair| is(&pair[0], &["-c", "/c", "/k", "-command", "--eval"]) && has_path(&pair[1]));
    let name = Path::new(program.trim()).file_name().map(|name| name.to_string_lossy().to_ascii_lowercase());
    match name.as_deref().map(|name| name.strip_suffix(".exe").unwrap_or(name)) {
        Some("cmd") => true,
        // A script gets them as they are. Everything else is one long command.
        Some("powershell" | "pwsh") => !before(&["-file", "-f"]),
        Some("wsl") => !before(&["-e", "--exec"]),
        Some("node" | "perl" | "ruby") => {
            is_code || words.windows(2).any(|pair| is(&pair[0], &["-e", "-p"]) && has_path(&pair[1]))
        }
        _ => is_code,
    }
}

#[cfg(test)]
#[path = "../../tests/unit/actions/own.rs"]
mod tests;
