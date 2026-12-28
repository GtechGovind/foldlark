//! Copies one file under its temporary name, then gives it the real one.

use std::{
    ffi::c_void,
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::Duration,
};

use backend_core::{items::ItemKind, operations::names::keep_both_name};
use windows::{
    Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{
            COPYFILE_FLAGS, COPYPROGRESSROUTINE_PROGRESS, CopyFileExW, FILE_ATTRIBUTE_COMPRESSED,
            FILE_ATTRIBUTE_INTEGRITY_STREAM, FILE_ATTRIBUTE_SPARSE_FILE, LPPROGRESS_ROUTINE_CALLBACK_REASON,
            MOVE_FILE_FLAGS, MoveFileExW, PROGRESS_CANCEL, PROGRESS_CONTINUE,
        },
    },
    core::HSTRING,
};

use super::{
    OperationError,
    between::{hold, remove},
    care::Care,
    exact::{copy_with_gaps, keep},
    listener::Replacement,
    partial::{Look, copy_large, partial_path},
    signals::Gate,
    verify::compare,
};

/// From this size on a file can go on where it was cut off. Smaller ones are quicker from the start.
pub(super) const LARGE: u64 = 64 << 20;
/// Only Windows knows how to keep these as they are.
const STORED_SPECIALLY: u32 =
    FILE_ATTRIBUTE_SPARSE_FILE.0 | FILE_ATTRIBUTE_COMPRESSED.0 | FILE_ATTRIBUTE_INTEGRITY_STREAM.0;
/// A virus scanner may look at a file that was just written, for a moment.
const RENAME_TRIES: u32 = 20;
const RENAME_WAIT: Duration = Duration::from_millis(10);

pub(super) struct Copier<'a> {
    pub gate: &'a Gate,
    pub care: Care,
    /// See [`super::fast::copy`].
    pub moving: bool,
    /// See [`crate::drives::WorkDrive::clones`].
    pub clones: bool,
    /// Copied, and also compared, by all threads together. See [`Self::bytes_done`].
    pub bytes: AtomicU64,
}

/// One file that Windows copies, for the function it calls meanwhile.
struct InWork<'a> {
    copier: &'a Copier<'a>,
    done: u64,
}

impl Copier<'_> {
    /// Copies one file and returns where it is. Both paths have the long form. Nothing half done is left behind,
    /// unless the drive went away: then a later try goes on with it.
    pub fn copy(
        &self,
        from: &Path,
        to: &Path,
        look: Look,
        attributes: u32,
        replace: bool,
    ) -> Result<PathBuf, OperationError> {
        self.copy_and_place(from, to, look, attributes, replace).map_err(|reason| {
            let reason = drive_or(reason, &[from, to]);
            if reason != OperationError::DriveGone {
                let now = fs::symlink_metadata(from).map_or(look, |data| Look::of(&data));
                for look in [look, now] {
                    // Mostly it was never made.
                    let _ = fs::remove_file(partial_path(from, look, to));
                }
            }
            reason
        })
    }

    /// Whether copies are read back. An original is only removed after that.
    pub fn compares(&self) -> bool {
        self.care.verify || self.moving
    }

    /// Bytes that are done with. A copy that is compared is halfway when it is written.
    pub fn bytes_done(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed) / if self.compares() { 2 } else { 1 }
    }

    fn moved(&self, bytes: i64) {
        self.bytes.fetch_add(bytes as u64, Ordering::Relaxed);
    }

    fn copy_and_place(
        &self,
        from: &Path,
        to: &Path,
        look: Look,
        attributes: u32,
        replace: bool,
    ) -> Result<PathBuf, OperationError> {
        // From here to its end nobody can write to an original that will be removed.
        let _held = self.moving.then(|| hold(from)).transpose()?;
        let is_exact = self.care.exact || self.moving;
        // Before reading it, which can change its date.
        let data = is_exact.then(|| fs::symlink_metadata(from)).transpose()?;
        let partial = self.write(from, to, look, attributes)?;
        if self.compares() {
            compare(from, &partial, self.gate, &|bytes| self.moved(bytes))?;
        }
        let place = if replace { put_over(&partial, to)? } else { put_at(&partial, to, ItemKind::File)? };
        let kept = data.map_or(Ok(()), |data| keep(from, &place, &data, self.care.exact));
        let ended = kept.and_then(|()| if self.moving { remove(from).map_err(OperationError::from) } else { Ok(()) });
        if ended.is_err() && !replace {
            // The original is still there, so nothing has happened.
            let _ = remove(&place);
        }
        ended.map(|()| place)
    }

    /// Writes the copy under its temporary name, and returns that.
    fn write(&self, from: &Path, to: &Path, look: Look, attributes: u32) -> Result<PathBuf, OperationError> {
        let moved = |bytes| self.moved(bytes);
        if look.size >= LARGE && !self.clones && attributes & STORED_SPECIALLY == 0 {
            return copy_large(from, to, self.gate, &moved);
        }
        let partial = partial_path(from, look, to);
        let has_gaps = attributes & FILE_ATTRIBUTE_SPARSE_FILE.0 != 0 && (self.care.exact || self.moving);
        if has_gaps && !self.clones && copy_with_gaps(from, &partial, self.gate, &moved)?.is_some() {
            return Ok(partial);
        }
        match self.copy_at_once(from, &partial) {
            // A hidden part that an earlier try left behind cannot be written again.
            Err(OperationError::AccessDenied) if fs::remove_file(&partial).is_ok() => self.copy_at_once(from, &partial),
            result => result,
        }
        .map(|()| partial)
    }

    fn copy_at_once(&self, from: &Path, partial: &Path) -> Result<(), OperationError> {
        let mut work = InWork { copier: self, done: 0 };
        // SAFETY: both texts and `work` live until the call returns, and `hear` is made for exactly this type.
        let copied = unsafe {
            CopyFileExW(
                &HSTRING::from(from),
                &HSTRING::from(partial),
                Some(hear),
                Some(std::ptr::from_mut(&mut work).cast::<c_void>().cast_const()),
                None,
                COPYFILE_FLAGS(0),
            )
        };
        if let Err(error) = copied {
            // Those bytes do not count any more.
            self.bytes.fetch_sub(work.done, Ordering::Relaxed);
            return Err(if self.gate.is_stopped() { OperationError::Cancelled } else { error.into() });
        }
        Ok(())
    }
}

/// Windows calls this at the start and after each part of a file.
unsafe extern "system" fn hear(
    _: i64,
    done: i64,
    _: i64,
    _: i64,
    _: u32,
    _: LPPROGRESS_ROUTINE_CALLBACK_REASON,
    _: HANDLE,
    _: HANDLE,
    work: *const c_void,
) -> COPYPROGRESSROUTINE_PROGRESS {
    // SAFETY: this is the `InWork` that `copy_at_once` gave. Nothing else uses it during the copy.
    let work = unsafe { &mut *work.cast_mut().cast::<InWork<'_>>() };
    let done = done.unsigned_abs();
    // With extra streams Windows counts those as well, so it only ever grows.
    work.copier.bytes.fetch_add(done.saturating_sub(work.done), Ordering::Relaxed);
    work.done = work.done.max(done);
    if work.copier.gate.pass() { PROGRESS_CONTINUE } else { PROGRESS_CANCEL }
}

/// Gives a complete item its real name, or a free one beside it when something took that name meanwhile.
pub(super) fn put_at(partial: &Path, to: &Path, kind: ItemKind) -> Result<PathBuf, OperationError> {
    at_free_name(to, kind, |place| rename_new(partial, place))
}

/// Calls `put` with `to`, and with the next free name as long as it finds something there.
pub(super) fn at_free_name(
    to: &Path,
    kind: ItemKind,
    put: impl Fn(&Path) -> Result<(), OperationError>,
) -> Result<PathBuf, OperationError> {
    let mut place = to.to_owned();
    loop {
        match put(&place) {
            Ok(()) => return Ok(place),
            Err(OperationError::AlreadyExists) => {
                let name = to.file_name().unwrap_or_default().to_string_lossy();
                let taken = |name: &str| fs::symlink_metadata(to.with_file_name(name)).is_ok();
                place = to.with_file_name(keep_both_name(&name, kind, &taken));
            }
            Err(reason) => return Err(reason),
        }
    }
}

/// Renames without ever replacing anything.
fn rename_new(from: &Path, to: &Path) -> Result<(), OperationError> {
    let (from, to) = (HSTRING::from(from), HSTRING::from(to));
    let mut tries = 0;
    loop {
        // SAFETY: both texts live until the call returns.
        let result = unsafe { MoveFileExW(&from, &to, MOVE_FILE_FLAGS(0)) }.map_err(OperationError::from);
        match result {
            Err(OperationError::InUse | OperationError::AccessDenied) if tries < RENAME_TRIES => {
                tries += 1;
                thread::sleep(RENAME_WAIT);
            }
            result => return result,
        }
    }
}

/// Takes the place of the file at `to` in one step.
fn put_over(partial: &Path, to: &Path) -> Result<PathBuf, OperationError> {
    if fs::symlink_metadata(to).is_err_and(|error| error.kind() == io::ErrorKind::NotFound) {
        return put_at(partial, to, ItemKind::File);
    }
    match (Replacement { to: to.to_owned(), give_back: None }).finish(partial) {
        (_, Some(reason)) => Err(reason),
        (place, None) => Ok(place.unwrap_or_else(|| to.to_owned())),
    }
}

/// "Not found" can also mean that the whole drive is gone.
pub(super) fn drive_or(reason: OperationError, paths: &[&Path]) -> OperationError {
    let is_gone = |path: &&Path| path.ancestors().last().is_some_and(|root| fs::metadata(root).is_err());
    let unclear = matches!(reason, OperationError::NotFound | OperationError::Failed);
    if unclear && paths.iter().any(is_gone) { OperationError::DriveGone } else { reason }
}
