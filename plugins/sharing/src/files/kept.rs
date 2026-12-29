//! Remembers where the files of a broken connection are, so that they can go on later.
//!
//! It is one small file in the folder of the app. A file that was sent has a token instead of a name: only the PC that
//! sent it can make the same one again, and only while the file is unchanged.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime},
};

use backend_core::{files::replace_file, locks::lock};
use serde::{Deserialize, Serialize};

use crate::crypto::{bytes, random, text};

pub type Token = [u8; 16];

/// A file that nobody goes on with is removed after this time.
const KEPT_FOR: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// The oldest go first.
const MOST: usize = 5000;

#[derive(Default)]
pub struct Kept {
    /// Without a place nothing is kept, and everything else works.
    path: Option<PathBuf>,
    turn: Mutex<()>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    /// Makes our tokens.
    key: String,
    files: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    token: String,
    #[serde(flatten)]
    file: Earlier,
    /// Seconds since 1970.
    since: u64,
}

/// A file that came earlier.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Earlier {
    pub path: PathBuf,
    /// How much of it is there.
    pub bytes: u64,
    /// It has its name, and belongs to the user.
    pub is_whole: bool,
}

impl Kept {
    /// `data` is the folder of the app.
    pub fn new(data: &Path) -> Self {
        Self { path: Some(data.join("sharing.json")), turn: Mutex::default() }
    }

    /// Makes the tokens of what this PC sends.
    pub fn key(&self) -> Option<Vec<u8>> {
        let _turn = lock(&self.turn);
        let mut saved = self.read()?;
        if let Some(key) = bytes(&saved.key).filter(|key| key.len() == 32) {
            return Some(key);
        }
        saved.key = text(&random::<32>().ok()?);
        self.write(&saved).then(|| bytes(&saved.key))?
    }

    /// What is there already of each of these files.
    pub fn find(&self, tokens: &[Option<Token>]) -> Vec<Option<Earlier>> {
        let saved = if tokens.iter().any(Option::is_some) { self.read() } else { None };
        let saved = saved.unwrap_or_default();
        let find = |token: &Token| {
            let token = text(token);
            let entry = saved.files.iter().find(|entry| entry.token == token)?;
            entry.file.is_there().then(|| entry.file.clone())
        };
        tokens.iter().map(|token| token.as_ref().and_then(find)).collect()
    }

    /// When that does not work, the parts are removed, because nobody would find them again.
    pub fn keep(&self, files: Vec<(Token, Earlier)>) -> bool {
        let _turn = lock(&self.turn);
        let new: Vec<_> = files.iter().map(|(_, file)| file.clone()).collect();
        let is_kept = self.read().is_some_and(|mut saved| {
            let (mut gone, since) = (Vec::new(), now());
            for (token, file) in files {
                let token = text(&token);
                gone.extend(saved.files.extract_if(.., |entry| entry.token == token && entry.file.path != file.path));
                saved.files.retain(|entry| entry.token != token);
                saved.files.push(Entry { token, file, since });
            }
            let more = saved.files.len().saturating_sub(MOST);
            gone.extend(saved.files.drain(..more));
            let is_kept = self.write(&saved);
            if is_kept {
                gone.iter().for_each(|entry| entry.file.remove_part());
            }
            is_kept
        });
        if !is_kept {
            new.iter().for_each(Earlier::remove_part);
        }
        is_kept
    }

    /// These have arrived, or nobody wants them any more. Removes their parts.
    pub fn forget(&self, tokens: &[Option<Token>]) {
        let tokens: Vec<_> = tokens.iter().flatten().map(|token| text(token)).collect();
        if !tokens.is_empty() {
            self.retain(|entry| !tokens.contains(&entry.token));
        }
    }

    /// Removes parts that nobody went on with.
    pub fn clean_up(&self) {
        let oldest = now().saturating_sub(KEPT_FOR.as_secs());
        self.retain(|entry| entry.since >= oldest);
    }

    fn retain(&self, wanted: impl Fn(&Entry) -> bool) {
        let _turn = lock(&self.turn);
        let Some(mut saved) = self.read() else { return };
        let gone: Vec<_> = saved.files.extract_if(.., |entry| !wanted(entry)).collect();
        if !gone.is_empty() && self.write(&saved) {
            gone.iter().for_each(|entry| entry.file.remove_part());
        }
    }

    /// One that is damaged counts as empty, and the files begin again. `None` when it cannot be read right now: then
    /// it must not be written either.
    fn read(&self) -> Option<Saved> {
        match fs::read(self.path.as_ref()?) {
            Ok(bytes) => Some(serde_json::from_slice(&bytes).unwrap_or_default()),
            Err(error) => (error.kind() == io::ErrorKind::NotFound).then(Saved::default),
        }
    }

    fn write(&self, saved: &Saved) -> bool {
        let Some(path) = &self.path else { return false };
        serde_json::to_vec(saved).is_ok_and(|bytes| replace_file(path, &bytes).is_ok())
    }
}

impl Earlier {
    fn is_there(&self) -> bool {
        fs::metadata(&self.path).is_ok_and(|now| now.is_file() && now.len() == self.bytes)
    }

    /// Whole files belong to the user, and so does a part that has changed.
    fn remove_part(&self) {
        if !self.is_whole && self.is_there() {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs()
}

#[cfg(test)]
#[path = "../../tests/unit/files/kept.rs"]
mod tests;
