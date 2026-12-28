//! The first half of a fast copy: finds everything there is to do, and makes the folders for it.

use std::{
    collections::HashSet,
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    time::Instant,
};

use windows::{
    Win32::Storage::FileSystem::{
        CreateDirectoryExW, FILE_ATTRIBUTE_ENCRYPTED, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
        FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_REPARSE_POINT,
    },
    core::HSTRING,
};

use super::{
    OperationError, Progress, Signals, Transfer,
    between::is_folder_link,
    fast::{Entry, Found, Inside, TICK, at},
    fast_file::drive_or,
    partial::Look,
    prepare::check_transfer,
    signals::Gate,
};
use crate::folders::long_path;

/// Links, encrypted files, and files that are only online. Reading the last ones would download them.
const NOT_OURS: u32 = FILE_ATTRIBUTE_REPARSE_POINT.0
    | FILE_ATTRIBUTE_ENCRYPTED.0
    | FILE_ATTRIBUTE_OFFLINE.0
    | FILE_ATTRIBUTE_RECALL_ON_OPEN.0
    | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0;

impl Found<'_> {
    /// Walks through everything. Only names, sizes and dates are read.
    pub(super) fn look(
        &mut self,
        gate: &Gate,
        signals: Signals<'_>,
        progress: &mut Progress,
        report: &mut dyn FnMut(Progress),
    ) {
        let mut next_report = Instant::now() + TICK;
        for (index, transfer) in self.list.iter().enumerate() {
            let paths = match (long_path(&transfer.from), long_path(&transfer.to)) {
                (Ok(from), Ok(to)) => (from, to),
                _ => (PathBuf::new(), PathBuf::new()),
            };
            let checked = if paths.0.as_os_str().is_empty() {
                Err(OperationError::BadName)
            } else {
                check_transfer(transfer).and_then(|_| Ok(fs::symlink_metadata(&paths.0)?))
            };
            self.paths.push(paths);
            match checked {
                Err(reason) => self.fail(index, reason, progress),
                Ok(data) => self.add(index, "".as_ref(), &data, progress),
            }
        }
        let mut at = 0;
        while at < self.folders.len() {
            if Instant::now() >= next_report {
                gate.follow(signals);
                report(Progress { failures: std::mem::take(&mut progress.failures), ..*progress });
                next_report = Instant::now() + TICK;
            }
            if !gate.pass() {
                return;
            }
            let (index, inside) = (self.folders[at].index, self.folders[at].inside.clone());
            if let Err(reason) = self.look_in(index, &inside, progress) {
                self.fail_inside(index, &inside, reason, progress);
            }
            at += 1;
        }
    }

    fn look_in(&mut self, index: usize, inside: &Path, progress: &mut Progress) -> Result<(), OperationError> {
        let mut entries = Vec::new();
        for entry in fs::read_dir(at(&self.paths[index].0, inside))? {
            let entry = entry?;
            // Windows gave these together with the name, so no file is opened.
            entries.push((entry.file_name(), entry.metadata()?));
        }
        for (name, data) in entries {
            self.add(index, &inside.join(name), &data, progress);
        }
        Ok(())
    }

    fn add(&mut self, index: usize, inside: &Path, data: &fs::Metadata, progress: &mut Progress) {
        if self.moving && is_folder_link(data) {
            return self.fail_inside(index, inside, OperationError::LinkStays, progress);
        }
        let entry = Entry { index, inside: inside.into(), look: Look::of(data), attributes: data.file_attributes() };
        let list = if entry.attributes & NOT_OURS != 0 {
            &mut self.for_windows
        } else if data.is_dir() {
            &mut self.folders
        } else {
            progress.bytes_total += entry.look.size;
            &mut self.files
        };
        list.push(entry);
        progress.items_total += 1;
    }

    pub(super) fn make_folders(&mut self, gate: &Gate, signals: Signals<'_>, progress: &mut Progress) {
        let mut missing: HashSet<(usize, Box<Path>)> = HashSet::new();
        for at_folder in 0..self.folders.len() {
            if at_folder % 256 == 0 {
                gate.follow(signals);
            }
            if !gate.pass() {
                for folder in &self.folders {
                    self.copied.outcomes[folder.index].failed.get_or_insert(OperationError::Cancelled);
                }
                return;
            }
            let (index, inside) = (self.folders[at_folder].index, self.folders[at_folder].inside.clone());
            // Without its folder nothing inside can be made, and one line about it is enough.
            let parent_missing = inside.parent().is_some_and(|parent| missing.contains(&(index, parent.into())));
            let made = if parent_missing { Ok(false) } else { self.make_folder(index, &inside).map(|()| true) };
            match made {
                Ok(true) => {
                    progress.items_done += 1;
                    if inside.as_os_str().is_empty() {
                        self.copied.outcomes[index].now_at = Some(self.list[index].to.clone());
                    }
                }
                Ok(false) => _ = missing.insert((index, inside)),
                Err(reason) => {
                    if inside.as_os_str().is_empty() {
                        self.fail(index, reason, progress);
                    } else {
                        self.fail_inside(index, &inside, reason, progress);
                    }
                    missing.insert((index, inside));
                }
            }
        }
        if !missing.is_empty() {
            let is_there = |entry: &Entry| {
                let parent = entry.inside.parent();
                parent.is_none_or(|parent| !missing.contains(&(entry.index, parent.into())))
            };
            self.files.retain(is_there);
            self.for_windows.retain(is_there);
            self.folders.retain(|entry| !missing.contains(&(entry.index, entry.inside.clone())));
        }
    }

    fn make_folder(&self, index: usize, inside: &Path) -> Result<(), OperationError> {
        let (from, to) = (at(&self.paths[index].0, inside), at(&self.paths[index].1, inside));
        // SAFETY: both texts live until the call returns.
        let made = unsafe { CreateDirectoryExW(&HSTRING::from(from.as_path()), &HSTRING::from(to.as_path()), None) };
        let Err(error) = made else { return Ok(()) };
        match OperationError::from(error) {
            // FAT has no place for some of what a folder can carry. The folder itself is what matters.
            OperationError::Failed | OperationError::AccessDenied => {
                fs::create_dir(&to).map_err(|error| drive_or(error.into(), &[&from, &to]))
            }
            reason => Err(drive_or(reason, &[&from, &to])),
        }
    }

    fn fail(&mut self, index: usize, reason: OperationError, progress: &mut Progress) {
        self.copied.outcomes[index].failed.get_or_insert(reason);
        progress.failures.push((index, reason));
    }

    fn fail_inside(&mut self, index: usize, inside: &Path, reason: OperationError, progress: &mut Progress) {
        progress.failures.push((index, reason));
        self.record(index, inside, reason);
    }

    pub(super) fn record(&mut self, index: usize, inside: &Path, reason: OperationError) {
        self.copied.outcomes[index].failed.get_or_insert(reason);
        if !inside.as_os_str().is_empty() && reason != OperationError::Cancelled {
            let Transfer { from, to, .. } = &self.list[index];
            self.copied.inside.push(Inside { index, from: from.join(inside), to: to.join(inside), reason });
        }
    }
}
