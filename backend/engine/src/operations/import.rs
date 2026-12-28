//! Copies from a camera or a phone. What is here already is skipped, so an import that was cut off goes on
//! where it was when it is started again.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use backend_core::{
    items::{ItemKind, day_folders},
    logs::{Job, events},
    operations::{
        Step,
        journal::OperationKind,
        names::{clean_name, keep_both_name, without_number},
    },
};
use backend_system::{
    drives::space,
    folders::{long_path, sum_up_and_see},
    operations::{Arriving, OperationError, Progress},
};

use super::{
    camera::{self, Camera, Import, Shot, What, is_same_time},
    look,
    work::Worker,
};

const REPORT_EVERY: Duration = Duration::from_millis(100);

/// The files that are here already, by their name in small letters and without the number of a second copy.
#[derive(Default)]
pub struct Here {
    known: HashMap<String, Vec<Known>>,
    /// What a crash left half done. Only the import itself may remove it: a look may run beside one.
    parts: Vec<PathBuf>,
}

struct Known {
    path: PathBuf,
    size: u64,
    modified: Option<SystemTime>,
}

/// How sure it is that a file is here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Match {
    New,
    /// The name is the same, and either the size or the date. Some phones change a photo on the way and tell
    /// the size it had before. Only the content can tell.
    Maybe,
    Here,
}

impl Here {
    /// Looks through everything below `folder`.
    pub fn read(folder: &Path, stopped: &dyn Fn() -> bool) -> Self {
        let mut here = Self::default();
        sum_up_and_see(&[folder.to_owned()], stopped, &mut |_, found| {
            let Some(found) = found else { return };
            let name = found.name.to_string_lossy();
            if Arriving::is_part(&name) {
                here.parts.push(found.path());
            } else {
                here.add(&name, found.path(), found.size, found.modified);
            }
        });
        here
    }

    fn add(&mut self, name: &str, path: PathBuf, size: u64, modified: Option<SystemTime>) {
        self.known.entry(key(name)).or_default().push(Known { path, size, modified });
    }

    /// Files with this name. Only those in `folder` when there is one.
    fn like<'a>(&'a self, shot: &Shot, folder: Option<&'a Path>) -> impl Iterator<Item = &'a Known> {
        let known = self.known.get(&key(&clean_name(&shot.name))).into_iter().flatten();
        known.filter(move |known| folder.is_none_or(|folder| known.path.parent() == Some(folder)))
    }

    pub fn find(&self, shot: &Shot, folder: Option<&Path>) -> Match {
        let mut found = Match::New;
        for known in self.like(shot, folder) {
            match (is_same_time(known.modified, shot.modified), known.size == shot.size) {
                (true, true) => return Match::Here,
                (false, false) => {}
                _ => found = Match::Maybe,
            }
        }
        found
    }
}

fn key(name: &str) -> String {
    without_number(name).to_lowercase()
}

/// The folder a file goes to.
pub fn folder_of(import: &Import, shot: &Shot) -> PathBuf {
    match (&import.what, shot.taken) {
        (What::These(_), _) => import.to.join(&shot.below),
        (What::New { .. }, Some(taken)) => import.to.join(day_folders(taken).iter().collect::<PathBuf>()),
        (What::New { undated }, None) => import.to.join(undated),
    }
}

/// Photos may lie anywhere below the folder. Other files are only compared with those at the same place.
pub fn only_in(import: &Import, shot: &Shot) -> Option<PathBuf> {
    matches!(import.what, What::These(_)).then(|| folder_of(import, shot))
}

impl Worker<'_> {
    pub fn import(&mut self, import: &Import) {
        let job = Job::start(events::CAMERA_IMPORT);
        let ended = camera::open(&import.from).and_then(|camera| self.import_from(camera.as_ref(), import));
        if let Err(reason) = ended {
            self.summary.problem.get_or_insert(reason.code());
        }
        if self.talk.cancelled() {
            return;
        }
        match self.summary.problem.or(self.talk.halted()) {
            Some(code) => job.failed(code),
            None => job.done(Some(self.summary.done as u64)),
        }
    }

    pub fn import_from(&mut self, camera: &dyn Camera, import: &Import) -> Result<(), OperationError> {
        let stopped = || self.talk.stopped();
        let mut shots = Vec::new();
        camera.shots(&import.what, &stopped, &mut |shot| shots.push(shot))?;
        fs::create_dir_all(long(&import.to)?)?;
        let here = match import.what {
            What::New { .. } => Here::read(&import.to, &stopped),
            What::These(_) => here_beside(import, &shots),
        };
        for part in &here.parts {
            // One that cannot go now goes the next time.
            let _ = fs::remove_file(part);
        }
        let mut new = Vec::new();
        for shot in shots {
            if stopped() {
                return Ok(());
            }
            let folder = only_in(import, &shot);
            let is_here = match here.find(&shot, folder.as_deref()) {
                Match::New => false,
                Match::Here => true,
                Match::Maybe => here
                    .like(&shot, folder.as_deref())
                    .any(|known| has_same_content(camera, &shot, &known.path, &stopped)),
            };
            if is_here { self.summary.identical += 1 } else { new.push(shot) }
        }
        let mut progress = Progress {
            items_total: new.len() as u64,
            bytes_total: new.iter().map(|shot| shot.size).sum(),
            ..Progress::default()
        };
        self.talk.progress(&progress);
        // Better to say it now than after half an hour.
        if space(&import.to).is_ok_and(|space| space.free < progress.bytes_total) {
            return Err(OperationError::DiskFull);
        }
        if new.is_empty() || !self.begin(OperationKind::Import) {
            return Ok(());
        }
        for shot in &new {
            if !self.hold(false).may_go_on() {
                break;
            }
            let folder = folder_of(import, shot);
            let before = progress.bytes_done;
            match self.bring_shot(camera, shot, &folder, &mut progress) {
                Ok(()) => self.summary.done += 1,
                Err(OperationError::Cancelled) => break,
                Err(reason) => {
                    self.talk.halt_on(reason);
                    if self.talk.stopped() {
                        break;
                    }
                    self.fail(Path::new(&shot.name), Some(&folder.join(clean_name(&shot.name))), reason.code());
                }
            }
            progress.items_done += 1;
            // Some phones change a photo on the way, and then its size is another one.
            progress.bytes_done = before + shot.size;
            self.talk.progress(&progress);
        }
        Ok(())
    }

    /// Copies one file. It is saved in the history before, and has its name only when it is complete.
    fn bring_shot(
        &mut self,
        camera: &dyn Camera,
        shot: &Shot,
        folder: &Path,
        progress: &mut Progress,
    ) -> Result<(), OperationError> {
        fs::create_dir_all(long(folder)?)?;
        let mut file = Arriving::new(folder)?;
        let (mut failed, mut told) = (None, Instant::now());
        let hold = self.hold(false);
        let read = camera.read(shot, &mut |part| {
            if let Err(reason) = file.write(part) {
                failed = Some(reason);
            }
            progress.bytes_done += part.len() as u64;
            if told.elapsed() >= REPORT_EVERY {
                told = Instant::now();
                self.talk.progress(progress);
            }
            failed.is_none() && hold.may_go_on()
        });
        drop(hold);
        if let Some(reason) = failed {
            return Err(reason);
        }
        match read {
            Ok(true) => {}
            Ok(false) => return Err(OperationError::Cancelled),
            // Every other file would fail as well, so this is a pause and not an error of the file.
            Err(_) if !camera.is_there() => return Err(OperationError::DriveGone),
            Err(reason) => return Err(reason),
        }
        loop {
            let to = free_place(folder, &clean_name(&shot.name));
            let step = Step::New { path: to.clone(), kind: ItemKind::File };
            let Some(ids) = self.plan(std::slice::from_ref(&step)) else { return Err(OperationError::Failed) };
            match file.finish(&to, shot.modified) {
                Ok(()) => {
                    ids.into_iter().for_each(|id| self.mark(id, &step, None));
                    return Ok(());
                }
                // Something took the name just now.
                Err(OperationError::AlreadyExists) => self.forget(&ids),
                Err(reason) => {
                    self.forget(&ids);
                    return Err(reason);
                }
            }
        }
    }
}

/// Only the places where the chosen files would go. The folder itself may hold a whole drive.
fn here_beside(import: &Import, shots: &[Shot]) -> Here {
    let mut here = Here::default();
    let mut folders: Vec<PathBuf> = shots.iter().map(|shot| folder_of(import, shot)).collect();
    folders.sort();
    folders.dedup();
    for folder in folders {
        for name in look::children(&folder).unwrap_or_default() {
            let path = folder.join(&name);
            if let Ok(Some(stamp)) = look::look(&path)
                && stamp.kind == ItemKind::File
            {
                here.add(&name.to_string_lossy(), path, stamp.size, stamp.modified);
            }
        }
    }
    here
}

fn long(folder: &Path) -> Result<PathBuf, OperationError> {
    long_path(folder).map_err(|_| OperationError::BadName)
}

fn free_place(folder: &Path, name: &str) -> PathBuf {
    let taken = |name: &str| !matches!(look::look(&folder.join(name)), Ok(None));
    folder.join(if taken(name) { keep_both_name(name, ItemKind::File, &taken) } else { name.to_owned() })
}

/// Reads both until they differ. Any doubt counts as different, because then the photo is copied.
fn has_same_content(camera: &dyn Camera, shot: &Shot, path: &Path, stopped: &dyn Fn() -> bool) -> bool {
    let Ok(mut file) = fs::File::open(path) else { return false };
    let mut ours = Vec::new();
    let read = camera.read(shot, &mut |theirs| {
        ours.resize(theirs.len(), 0);
        !stopped() && std::io::Read::read_exact(&mut file, &mut ours).is_ok() && ours == theirs
    });
    // Ours may go on after theirs has ended.
    read == Ok(true) && matches!(std::io::Read::read(&mut file, &mut [0]), Ok(0))
}
