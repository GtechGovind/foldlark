//! Search inside files. The plugin `text-index` reads them, and here its answers are checked and put in order.

use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    path::{Component, PathBuf},
    time::{Duration, UNIX_EPOCH},
};

use backend_core::{
    items::{Item, ItemKind},
    organise::place_key,
    search::{Find, Hit, Inside, Looked, MatchLine, TextAsk, TextDone, TextPart, Words, is_within},
};
use backend_index::{Found, Scope};
use plugin_api::{Plugin, PluginError};

use crate::{
    Cancel,
    files::clock_offset,
    search::{Answer, Send, State},
    session::find_drives,
    text_index::TextIndex,
    unignored::Unignored,
};

/// The plugin says at least twice in a second that it goes on. One slow drive may hold it up for a while.
const SILENCE: Duration = Duration::from_secs(30);
/// More than the plugin ever sends for one search.
const MOST: usize = 5000;
/// Letters of a line. The plugin cuts long ones shorter than this.
const LONGEST: usize = 1000;

/// What a search inside files knows besides the files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InsideFiles {
    /// Where it was found, by file. The text is empty when only the name, size or date had to fit.
    pub lines: HashMap<PathBuf, MatchLine>,
    pub looked: Looked,
    /// There is more than anyone reads, so the rest was left out.
    pub is_cut: bool,
}

/// What reads the files, and how many results are kept.
pub struct Reader<'a> {
    pub plugin: &'a Plugin,
    pub index: &'a TextIndex,
    pub limit: usize,
    /// Nothing but these files, when that is known already.
    pub only: Option<Vec<PathBuf>>,
}

/// Sends what is found as it comes. The last answer is `Complete`.
pub fn find(reader: &Reader, words: &Words, scope: &Scope, unignored: &mut Unignored, events: Send, cancel: &Cancel) {
    // When nobody listens any more, `cancel` is set as well.
    let mut tell = |answer: &Answer| _ = events.send(Ok(answer.clone()));
    if let Err(code) = each(reader, words, scope, unignored, cancel, &mut tell) {
        events.send(Err(code));
    }
}

/// The same for whoever wants to hear of it in another way.
pub fn each(
    Reader { plugin, index, limit, only }: &Reader,
    words: &Words,
    scope: &Scope,
    unignored: &mut Unignored,
    cancel: &Cancel,
    tell: &mut dyn FnMut(&Answer),
) -> Result<(), &'static str> {
    let state = State::ReadingFiles;
    let mut answer = Answer { found: Vec::new(), total: 0, state, inside: Some(InsideFiles::default()) };
    let has_text = words.inside().is_some_and(|inside| !Inside::is_empty(inside));
    if !has_text && words.details().is_empty() {
        // Nothing was typed yet that a file could hold.
        tell(&Answer { state: State::Complete, ..answer });
        return Ok(());
    }
    let is_stopped = || cancel.is_stopped();
    let places = match only {
        Some(files) => folders_of(files),
        None => places(scope, &is_stopped),
    };
    let below = only.is_none() && !matches!(scope, Scope::Folder(_));
    let only: Option<HashSet<_>> = only.as_ref().map(|files| files.iter().map(|file| place_key(file)).collect());
    let (known, changed) = index.known();
    let ask = TextAsk::Find(Find {
        typed: words.typed().into(),
        clock: clock_offset(),
        places: places.clone(),
        below,
        index: !known.is_empty(),
        known,
        changed,
    });
    let mut on_part = |part| {
        match part {
            TextPart::Hits(hits) => {
                let is_ours = |found: &Found| match &only {
                    Some(only) => only.contains(&place_key(&found.path)),
                    None => places.iter().any(|place| is_within(&found.path, place)),
                };
                let hits = hits.into_iter().filter_map(checked).filter(|(found, _)| is_ours(found));
                let (found, lines): (Vec<_>, Vec<_>) = hits.unzip();
                let mut lines: HashMap<_, _> = found.iter().map(|found| found.path.clone()).zip(lines).collect();
                let found = unignored.only(found);
                let found = found.into_iter().filter_map(|found| {
                    let line = lines.remove(&found.path)?;
                    Some((found, line))
                });
                answer.add(found, *limit);
            }
            TextPart::Progress(looked) => answer.looked(looked, false),
        }
        tell(&answer);
    };
    let result: Result<TextDone, _> = plugin.call(&ask, SILENCE, &is_stopped, &mut on_part);
    match result {
        Ok(done) => {
            answer.looked(done.looked, done.is_cut);
            answer.state = State::Complete;
            tell(&answer);
            Ok(())
        }
        Err(PluginError::Stopped) => Ok(()),
        Err(error) => Err(code(&error)),
    }
}

impl Answer {
    fn add(&mut self, new: impl Iterator<Item = (Found, MatchLine)>, limit: usize) {
        let Some(inside) = &mut self.inside else { return };
        for (found, line) in new.take(MOST.saturating_sub(self.total)) {
            // The same file twice would be two rows with one name.
            if inside.lines.insert(found.path.clone(), line).is_none() {
                self.total += 1;
                self.found.push(found);
            }
        }
        self.found.sort_by_key(|found| Reverse(found.rank));
        for left_out in self.found.drain(limit.min(self.found.len())..) {
            inside.lines.remove(&left_out.path);
        }
    }

    fn looked(&mut self, looked: Looked, is_cut: bool) {
        if let Some(inside) = &mut self.inside {
            (inside.looked, inside.is_cut) = (looked, is_cut);
        }
    }
}

/// Each folder that one of `files` is in.
fn folders_of(files: &[PathBuf]) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = files.iter().filter_map(|file| Some(file.parent()?.into())).collect();
    folders.sort_unstable();
    folders.dedup();
    folders
}

/// The folders to look through. The user's own files come first, and everything else on the drives after them.
fn places(scope: &Scope, is_stopped: &dyn Fn() -> bool) -> Vec<PathBuf> {
    if let Scope::Folder(folder) | Scope::Below(folder) = scope {
        return vec![folder.clone()];
    }
    let mut places: Vec<PathBuf> = std::env::home_dir().into_iter().filter(|home| home.is_absolute()).collect();
    find_drives(is_stopped, &mut |drive| places.push(drive));
    places
}

/// The plugin reads files that anyone may have made, so it is not believed blindly. `None` when something is odd.
fn checked(hit: Hit) -> Option<(Found, MatchLine)> {
    let Hit { path, size, modified, hidden, system, rank, line } = hit;
    let is_plain = path.is_absolute() && !path.components().any(|part| part == Component::ParentDir);
    let name = path.file_name()?.to_str()?.to_owned();
    let mut last = 0;
    let marks_fit = line.marks.iter().all(|(from, to)| {
        let fits = last <= *from && from < to && line.text.get(*from..*to).is_some();
        last = *to;
        fits
    });
    let is_drawable = line.text.len() <= LONGEST * 4 && !line.text.chars().any(char::is_control);
    let modified = (modified != 0).then(|| UNIX_EPOCH + Duration::from_secs(modified.into()));
    let item = Item { name, kind: ItemKind::File, size, modified, hidden, system, cloud_only: false };
    (is_plain && marks_fit && is_drawable).then_some((Found { path, item, rank }, line))
}

/// What the window can say something about.
fn code(error: &PluginError) -> &'static str {
    match error {
        PluginError::Failed(code) => match code.as_str() {
            "bad_pattern" => "bad_pattern",
            "missing" | "not_found" => "missing",
            "drive_gone" => "drive_gone",
            "access_denied" => "access_denied",
            _ => "plugin_failed",
        },
        error => error.code(),
    }
}

#[cfg(test)]
#[path = "../tests/unit/inside.rs"]
mod tests;
