//! All photos and videos of the user's photo folders, by the day they were taken.

use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant, UNIX_EPOCH},
};

use backend_core::{
    items::{Item, ItemKind, Taken, is_photo, taken_in_name},
    logs::{Job, events},
    navigation::{Place, is_remote},
    store::{PhotoDate, PhotoDates},
};
use backend_system::{
    apps::{MyFolder, my_folder},
    folders::{Notice, Woken, sum_up_and_see},
    media::{TakenBy, taken_by_start, taken_by_windows},
    signal::Signal,
};

use crate::{
    Cancel, Running, Shared,
    files::{Files, FolderEvent, InBin, Look, OnBatch, OpenFolder, Refresher, clock_offset},
    operations::without_nested,
    settings::SettingsStore,
};

/// Photos that come together. Few enough that the first ones are there at once.
const BATCH: usize = 512;
/// Files read at the same time. A disk that turns gets slower with more.
const READERS: usize = 4;
/// Windows is asked about so many before they appear.
const HARD_BATCH: usize = 64;
/// News comes in crowds, such as while many files are copied in.
const JOIN: Duration = Duration::from_secs(1);
/// Looking through all folders again is work, so there is a rest after it.
const REST: Duration = Duration::from_secs(5);
/// The rest is this many times as long as the look before.
const SHARE: u32 = 20;
/// Looking waits no longer than this for the watches of all folders.
const LISTEN: Duration = Duration::from_secs(1);

/// The photos of the user.
#[derive(Clone)]
pub struct Photos(Shared, Files);

impl Photos {
    pub(crate) fn new(shared: &Shared, files: &Files) -> Self {
        Self(shared.clone(), files.clone())
    }

    /// The folders the user has chosen, or Windows' own for pictures. Photos on a server would all have to come here.
    pub fn folders(&self, settings: &SettingsStore) -> Vec<PathBuf> {
        let chosen: Vec<PathBuf> = settings
            .read(|now| now.photo_folders.iter().map(PathBuf::from).filter(|folder| !is_remote(folder)).collect());
        if chosen.is_empty() { my_folder(MyFolder::Pictures).into_iter().collect() } else { chosen }
    }

    /// Where new photos go.
    pub fn import_folder(&self, settings: &SettingsStore) -> Option<PathBuf> {
        let chosen = settings.read(|now| now.import_folder.clone());
        if chosen.is_empty() || is_remote(Path::new(&chosen)) {
            self.folders(settings).into_iter().next()
        } else {
            Some(chosen.into())
        }
    }

    /// Finds the photos in `folders` and keeps following them.
    pub(crate) fn open(&self, folders: Vec<PathBuf>, look: Look) -> io::Result<(Running<FolderEvent>, OpenFolder)> {
        // A folder inside another would bring its photos twice.
        let folders = without_nested(folders);
        let (shared, inside) = (self.0.clone(), folders.clone());
        // How many milliseconds the last look through all folders took.
        let cost = Arc::new(AtomicU64::new(0));
        let took = cost.clone();
        // Each watch drops its end once it hears of changes, so that nothing new is missed while we look.
        let (listening, all_listen) = mpsc::channel::<()>();
        let opened = Instant::now();
        let gather = Box::new(move |cancel: &Cancel, on_batch: OnBatch| {
            let _ = all_listen.recv_timeout(LISTEN);
            let started = Instant::now();
            let gathered = gather(&shared, &inside, cancel, on_batch);
            took.store(started.elapsed().as_millis() as u64, Ordering::Relaxed);
            gathered
        });
        let (running, mut open) = self.1.open_with(&Place::Photos, look, None, Some(gather))?;
        let closed = Arc::new(Signal::new()?);
        for folder in folders {
            let (refresher, closed, cost) = (open.refresher(), closed.clone(), cost.clone());
            let listening = listening.clone();
            let watch = move || {
                // A folder on a drive that is not here now is not watched.
                let Ok(notice) = Notice::of_everything(&folder) else { return };
                drop(listening);
                // A slow drive kept nobody waiting, so it may have missed something.
                if opened.elapsed() < LISTEN || refresher.refresh() {
                    follow(&notice, &refresher, &closed, &cost);
                }
            };
            // Without a thread, new photos appear after F5.
            let _ = thread::Builder::new().name("photo watch".into()).spawn(watch);
        }
        open.on_close(closed);
        Ok((running, open))
    }
}

/// Asks for the photos again when `notice` tells of a change, until `closed` is set.
fn follow(notice: &Notice, refresher: &Refresher, closed: &Signal, cost: &AtomicU64) {
    while notice.wait(closed, None) == Woken::Changed {
        while notice.wait(closed, Some(JOIN)) == Woken::Changed {}
        if closed.is_set() || !refresher.refresh() {
            return;
        }
        // Where something changes all the time, looking must stay a small part of the work.
        if closed.wait(REST.max(Duration::from_millis(cost.load(Ordering::Relaxed)) * SHARE)) {
            return;
        }
    }
}

/// Gives every photo below `folders`. Those that were never read come after the others, because reading takes time.
/// The very last are those that only Windows can read, which takes much longer.
fn gather(shared: &Shared, folders: &[PathBuf], cancel: &Cancel, on_batch: OnBatch) -> Result<(), &'static str> {
    let job = Job::start(events::FOLDER_OPEN);
    let is_whole = folders.iter().all(|folder| folder.is_dir());
    if !is_whole && !folders.iter().any(|folder| folder.is_dir()) {
        job.failed("not_found");
        return Err("not_found");
    }
    // Without the database every photo is read again. It is slower, and nothing else.
    let mut known = shared.with_store(|store| store.photo_dates().ok()).ok().flatten().unwrap_or_default();
    let offset = clock_offset();
    let (mut ready, mut unread, mut count) = (Vec::new(), Vec::new(), 0_u64);
    let mut give = |rows: &mut Vec<(PhotoDate, bool)>| {
        if rows.is_empty() {
            return;
        }
        if count == 0 {
            job.step(".first_rows", Some(rows.len() as u64));
        }
        count += rows.len() as u64;
        let (items, places) = rows.drain(..).map(|(photo, cloud_only)| row(photo, cloud_only, offset)).unzip();
        on_batch(items, places);
    };
    let stopped = || cancel.is_stopped();
    let sum = sum_up_and_see(folders, &stopped, &mut |_, found| {
        let Some(found) =
            found.filter(|found| is_photo(&found.name.to_string_lossy()) && !is_internal(found.folder, folders))
        else {
            return;
        };
        let mut photo = PhotoDate { path: found.path(), size: found.size, modified: found.modified, taken: None };
        match known.take(&photo) {
            Some(taken) => photo.taken = taken,
            // Its name may tell the day. Reading it would download it.
            None if found.cloud_only => {}
            None => return unread.push(photo),
        }
        ready.push((photo, found.cloud_only));
        if ready.len() >= BATCH {
            give(&mut ready);
        }
    });
    give(&mut ready);
    let mut read = |photos: Vec<PhotoDate>| {
        if !stopped() {
            // When it cannot be saved, it is read again the next time.
            let _ = shared.with_store(|store| store.save_photo_dates(&photos));
            give(&mut photos.into_iter().map(|photo| (photo, false)).collect());
        }
    };
    let mut hard = Vec::new();
    for photos in unread.chunks_mut(BATCH) {
        let is_hard = read_dates(photos, cancel, by_start);
        let (later, now) = photos.iter().cloned().zip(is_hard).partition::<Vec<_>, _>(|(_, is_hard)| *is_hard);
        hard.extend(later.into_iter().map(|(photo, _)| photo));
        read(now.into_iter().map(|(photo, _)| photo).collect());
    }
    for photos in hard.chunks_mut(HARD_BATCH) {
        read_dates(photos, cancel, by_windows);
        read(photos.to_vec());
    }
    let Some(sum) = sum.filter(|_| !stopped()) else { return Ok(()) };
    // A drive that is away comes back with its photos, so then nothing is forgotten.
    if sum.unread == 0 && is_whole {
        forget(shared, known);
    }
    job.done(Some(count));
    Ok(())
}

/// Deleted files, and what programs keep for themselves. On a whole drive they would be among the photos.
fn is_internal(folder: &Path, chosen: &[PathBuf]) -> bool {
    // A folder that the user chose counts, whatever it is called.
    let below = chosen.iter().find_map(|chosen| folder.strip_prefix(chosen).ok()).unwrap_or(folder);
    below.components().any(|part| part.as_os_str().to_string_lossy().starts_with(['$', '.']))
}

fn forget(shared: &Shared, known: PhotoDates) {
    let gone = known.rest();
    if !gone.is_empty() {
        // The next time tries it again.
        let _ = shared.with_store(|store| store.forget_photo_dates(&gone));
    }
}

/// Reads one date, with a place for the bytes. Returns whether it has to be read in another way.
type ReadDate = fn(&mut PhotoDate, &mut Vec<u8>) -> bool;

fn by_start(photo: &mut PhotoDate, start: &mut Vec<u8>) -> bool {
    match taken_by_start(&photo.path, start) {
        Ok(TakenBy::Start(taken)) => photo.taken = taken,
        Ok(TakenBy::Windows) => return true,
        // One that cannot be read now has no date. It is asked again when it changes.
        Err(_) => {}
    }
    false
}

fn by_windows(photo: &mut PhotoDate, _: &mut Vec<u8>) -> bool {
    photo.taken = taken_by_windows(&photo.path);
    false
}

/// Reads the dates of `photos`, some at the same time. Gives for each what `read` returned.
fn read_dates(photos: &mut [PhotoDate], cancel: &Cancel, read: ReadDate) -> Vec<bool> {
    let part = photos.len().div_ceil(READERS).max(1);
    let read = |photos: &mut [PhotoDate]| {
        let mut start = Vec::new();
        photos.iter_mut().map(|photo| !cancel.is_stopped() && read(photo, &mut start)).collect::<Vec<bool>>()
    };
    thread::scope(|scope| {
        let (first, rest) = photos.split_at_mut(part.min(photos.len()));
        let others: Vec<_> = rest.chunks_mut(part).map(|photos| scope.spawn(move || read(photos))).collect();
        let mut all = read(first);
        for other in others {
            match other.join() {
                Ok(some) => all.extend(some),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        all
    })
}

/// `offset` is what the clock of this PC adds to world time. A photo shows the time of the camera's own clock.
fn row(photo: PhotoDate, cloud_only: bool, offset: i64) -> (Item, InBin) {
    let world = photo.taken.or_else(|| day_of_path(&photo.path)).and_then(|taken| u64::try_from(taken - offset).ok());
    let item = Item {
        name: photo.path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        kind: ItemKind::File,
        size: photo.size,
        modified: world.map(|seconds| UNIX_EPOCH + Duration::from_secs(seconds)),
        hidden: false,
        system: false,
        cloud_only,
    };
    (item, InBin { original: photo.path.clone(), path: photo.path })
}

/// The day in the name of a file, or of the folder it is in.
pub(crate) fn day_of_path(path: &Path) -> Option<Taken> {
    let day = |path: &Path| taken_in_name(&path.file_name()?.to_string_lossy());
    day(path).or_else(|| day(path.parent()?))
}

#[cfg(test)]
#[path = "../tests/unit/photos.rs"]
mod tests;
