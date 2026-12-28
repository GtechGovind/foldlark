//! Whether a file still has the contents that Git knows.

use std::{
    fs::{self, File},
    io::{self, Read},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

use backend_system::security::hash::{Hash, Kind};

const STEP: usize = 256 * 1024;
/// A file up to this size is also compared with the line ends of the other kind.
const TEXT: u64 = 16 << 20;
/// Bytes that one question may read. A copied project has new dates everywhere, and would be read as a whole.
const MOST: u64 = 2 << 30;

/// Reads files, but not without end.
pub struct Reader(AtomicU64);

impl Default for Reader {
    fn default() -> Self {
        Self(AtomicU64::new(MOST))
    }
}

impl Reader {
    /// `None` when it cannot be told: too much was read already, it was stopped, or the file is closed to us.
    pub fn is_same(&self, path: &Path, is_link: bool, id: &[u8], stopped: &dyn Fn() -> bool) -> Option<bool> {
        let kind = if id.len() == Kind::Sha1.size() { Kind::Sha1 } else { Kind::Sha256 };
        if is_link && let Ok(target) = fs::read_link(path) {
            let target = target.to_string_lossy().replace('\\', "/");
            return Some(named(kind, target.as_bytes()).ok()? == id);
        }
        let file = File::open(path).ok()?;
        let size = file.metadata().ok()?.len();
        self.0.try_update(Ordering::Relaxed, Ordering::Relaxed, |left| left.checked_sub(size)).ok()?;
        if size > TEXT {
            return stream(kind, file, size, stopped).ok()?.map(|found| found == id);
        }
        let mut bytes = Vec::with_capacity(size as usize);
        file.take(TEXT).read_to_end(&mut bytes).ok()?;
        if named(kind, &bytes).ok()? == id {
            return Some(true);
        }
        // Git may turn line ends around when it writes a file. Which way is a matter of many settings, so a
        // file that differs in nothing else counts as the same.
        let has_other_ends = bytes.windows(2).any(|pair| pair == b"\r\n") && !bytes.contains(&0);
        Some(has_other_ends && named(kind, &with_plain_ends(&bytes)).ok()? == id)
    }
}

/// How Git calls contents: the hash of a short head and all bytes.
fn named(kind: Kind, bytes: &[u8]) -> io::Result<Vec<u8>> {
    let mut hash = Hash::new(kind)?;
    hash.add(format!("blob {}\0", bytes.len()).as_bytes())?;
    hash.add(bytes)?;
    Ok(hash.finish()?)
}

fn stream(kind: Kind, mut file: File, size: u64, stopped: &dyn Fn() -> bool) -> io::Result<Option<Vec<u8>>> {
    let mut hash = Hash::new(kind)?;
    hash.add(format!("blob {size}\0").as_bytes())?;
    let mut bytes = vec![0; STEP];
    loop {
        if stopped() {
            return Ok(None);
        }
        match file.read(&mut bytes)? {
            0 => return Ok(Some(hash.finish()?)),
            read => hash.add(&bytes[..read])?,
        }
    }
}

fn with_plain_ends(bytes: &[u8]) -> Vec<u8> {
    let mut plain = Vec::with_capacity(bytes.len());
    for (at, byte) in bytes.iter().enumerate() {
        if *byte != b'\r' || bytes.get(at + 1) != Some(&b'\n') {
            plain.push(*byte);
        }
    }
    plain
}

#[cfg(test)]
#[path = "../../tests/unit/state/contents.rs"]
mod tests;
