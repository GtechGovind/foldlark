//! Copies of files on servers, so that programs on this PC can open them and we can show what is inside.
//!
//! They can only be read, because nothing that is written there would go back to the server.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard, Once, PoisonError,
        atomic::{AtomicU32, Ordering},
    },
    time::SystemTime,
};

use backend_core::items::ItemKind;
use backend_system::{folders::long_path, operations::OperationError};
use plugin_api::{
    Progress, Wish,
    remote::{End, Part, Question, Step},
};

use super::places::{Spot, ask_resting, look, reason, spot};
use crate::Shared;

/// The copies that were made since the start. A file that changed since has another key.
pub struct Copies {
    folder: PathBuf,
    shared: Shared,
    is_clean: Once,
    next: AtomicU32,
    made: Mutex<HashMap<Key, PathBuf>>,
}

type Key = (PathBuf, u64, SystemTime);

impl Copies {
    pub fn new(shared: &Shared) -> Self {
        let (folder, shared) = (shared.data.join("opened"), shared.clone());
        Self { folder, shared, is_clean: Once::new(), next: AtomicU32::new(0), made: Mutex::default() }
    }

    fn made(&self) -> MutexGuard<'_, HashMap<Key, PathBuf>> {
        self.made.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A copy of the file at `path`, made now or a moment ago. Fails with "too_large" for more than `most` bytes.
pub fn copy_of(
    path: &Path,
    most: u64,
    wish: &dyn Fn() -> Wish,
    on_progress: &mut dyn FnMut(Progress),
) -> Result<PathBuf, OperationError> {
    let entry = look(path)?.ok_or(OperationError::NotFound)?;
    if entry.kind == ItemKind::Folder {
        return Err(OperationError::NotFound);
    }
    if entry.size > most {
        return Err(OperationError::Remote("too_large"));
    }
    let Spot { remote, server, inside } = spot(path)?;
    let copies = &remote.copies;
    // Without a date nobody can say whether the file changed since.
    let key = entry.modified.map(|modified| (path.to_owned(), entry.size, modified));
    if let Some(copy) = key.as_ref().and_then(|key| copies.made().get(key).cloned())
        && copy.metadata().is_ok_and(|copy| copy.len() == entry.size)
    {
        return Ok(copy);
    }
    // Those of the last time. Nothing of this time is there yet.
    copies.is_clean.call_once(|| _ = copies.shared.when_alone(|| remove(&copies.folder)));
    // One that is still open since then keeps its folder.
    let folder = loop {
        let folder = copies.folder.join(copies.next.fetch_add(1, Ordering::Relaxed).to_string());
        if !folder.exists() {
            break folder;
        }
    };
    fs::create_dir_all(&folder)?;
    let copy = folder.join(path.file_name().ok_or(OperationError::BadName)?);
    let to = long_path(&copy).map_err(|_| OperationError::BadName)?;
    let step =
        Step::Copy { from: End::There { server: 0, path: inside }, to: End::Here(to), replace: false, moving: false };
    let mut ended = Err(OperationError::Failed);
    let mut take = |part| match part {
        Part::Progress(progress) => on_progress(progress),
        Part::Ended(_, how) => ended = how.map_err(|code| reason(&code)),
        _ => {}
    };
    let asked = ask_resting(&remote, &Question::Work { servers: vec![server], steps: vec![step] }, wish, &mut take);
    asked.map(drop).and(ended).inspect_err(|_| remove(&folder))?;
    let mut rights = fs::metadata(&copy)?.permissions();
    rights.set_readonly(true);
    fs::set_permissions(&copy, rights)?;
    if let Some(key) = key {
        copies.made().insert(key, copy.clone());
    }
    Ok(copy)
}

/// Removes our copies below `folder`. One that a program has open stays until the next time.
fn remove(folder: &Path) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        match entry.metadata() {
            Ok(data) if data.is_dir() => remove(&path),
            Ok(data) => {
                let mut rights = data.permissions();
                #[expect(clippy::permissions_set_readonly_false, reason = "Windows has only this one, for everybody")]
                rights.set_readonly(false);
                let _ = fs::set_permissions(&path, rights);
                let _ = fs::remove_file(&path);
            }
            Err(_) => {}
        }
    }
    let _ = fs::remove_dir(folder);
}
