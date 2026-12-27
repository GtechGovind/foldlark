//! Many small pictures at once, on a few threads.

use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::{Condvar, Mutex, PoisonError},
    thread,
    time::Duration,
};

use backend_core::logs::{Job, events::THUMBS_LOAD};
use backend_system::media::{self, IconOf, load_icon, load_thumbnails};

use super::{Parts, Picture, Wanted, is_picture};
use crate::{Cancel, Events};

/// How often a waiting worker looks whether it is still needed.
const LOOK_AGAIN: Duration = Duration::from_millis(20);

/// Lets only a few workers run at once, over all jobs.
pub struct Slots {
    free: Mutex<usize>,
    freed: Condvar,
}

/// Permission to work, given back when dropped.
struct Slot<'a>(&'a Slots);

impl Slots {
    pub fn new(count: usize) -> Self {
        Self { free: Mutex::new(count), freed: Condvar::new() }
    }

    /// Waits for a turn. `None` when the job was cancelled first.
    fn take(&self, cancel: &Cancel) -> Option<Slot<'_>> {
        let mut free = self.free.lock().unwrap_or_else(PoisonError::into_inner);
        while !cancel.is_stopped() {
            if *free > 0 {
                *free -= 1;
                return Some(Slot(self));
            }
            free = self.freed.wait_timeout(free, LOOK_AGAIN).unwrap_or_else(PoisonError::into_inner).0;
        }
        None
    }
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        *self.0.free.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        self.0.freed.notify_one();
    }
}

pub fn thumbnails(parts: &Parts, wanted: Vec<Wanted>, edge: u32, events: &Events<(usize, Picture)>, cancel: &Cancel) {
    let wanted: Vec<_> = wanted.into_iter().filter(|file| is_picture(&file.path)).collect();
    if wanted.is_empty() {
        return;
    }
    let Ok(saved) = parts.saved() else {
        return Job::start(THUMBS_LOAD).failed("no_saved_folder");
    };
    // Dealt out like cards, so that every worker starts with the files that matter most.
    let count = super::PICTURE_WORKERS.min(wanted.len());
    let mut lanes = vec![(Vec::new(), Vec::new()); count];
    for (index, file) in wanted.into_iter().enumerate() {
        let (ids, files) = &mut lanes[index % count];
        ids.push(file.id);
        files.push(media::Wanted { path: file.path, size: file.size, modified: file.modified });
    }
    let work = |(ids, files): &(Vec<usize>, Vec<media::Wanted>)| {
        let Some(_slot) = parts.picture_slots.take(cancel) else { return };
        load_thumbnails(files, edge, saved, &|| cancel.is_stopped(), &mut |batch| {
            for thumbnail in batch {
                // A file without a picture keeps its icon. The window left when sending fails.
                if let Ok(pixels) = thumbnail.result {
                    events.send((ids[thumbnail.index], pixels.into()));
                }
            }
        });
    };
    thread::scope(|scope| {
        for lane in &lanes[1..] {
            let started = thread::Builder::new().name("thumbnails".into()).spawn_scoped(scope, move || work(lane));
            if started.is_err() {
                // Windows has no thread to spare, so this one does the work.
                work(lane);
            }
        }
        work(&lanes[0]);
    });
}

pub fn icons(
    slots: &Slots,
    wanted: &[(usize, PathBuf)],
    edge: u32,
    events: &Events<(usize, Picture)>,
    cancel: &Cancel,
) {
    let Some(_slot) = slots.take(cancel) else { return };
    // Most files of a folder share a few kinds. The name is the ending, and a folder has none.
    let mut kinds: HashMap<Option<String>, Option<Picture>> = HashMap::new();
    for (id, path) in wanted {
        if cancel.is_stopped() {
            return;
        }
        let ending = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        let icon = if fs::metadata(path).is_ok_and(|details| details.is_dir()) {
            kinds.entry(None).or_insert_with(|| load(IconOf::Folder, edge)).clone()
        } else if ending == "exe" || ending == "ico" {
            // An online-only program is not read, so it gets the icon of its kind.
            load(IconOf::Program(path), edge).or_else(|| of_kind(&mut kinds, ending, edge))
        } else {
            of_kind(&mut kinds, ending, edge)
        };
        if let Some(icon) = icon
            && !events.send((*id, icon))
        {
            return;
        }
    }
}

fn of_kind(kinds: &mut HashMap<Option<String>, Option<Picture>>, ending: String, edge: u32) -> Option<Picture> {
    kinds.entry(Some(ending.clone())).or_insert_with(|| load(IconOf::Type(&ending), edge)).clone()
}

/// Without an icon the list shows its own drawing, so the reason does not matter.
fn load(of: IconOf, edge: u32) -> Option<Picture> {
    load_icon(of, edge).ok().map(Picture::from)
}

#[cfg(test)]
mod tests {
    use super::super::samples::*;
    use super::*;
    use std::{path::Path, sync::mpsc};

    fn wanted(id: usize, path: &Path) -> Wanted {
        let details = fs::metadata(path).unwrap();
        Wanted { id, path: path.into(), size: details.len(), modified: details.modified().ok() }
    }

    #[test]
    fn thumbnails_come_with_their_ids_and_bad_files_are_left_out() {
        let folder = TestFolder::new();
        let mut files = Vec::new();
        for id in 0..20 {
            let path = folder.file(&format!("{id}.bmp"), &bmp(400, 200, [10, 20, 200]));
            files.push(wanted(id, &path));
        }
        files.push(wanted(90, &folder.file("bad.png", b"no picture")));
        files.push(wanted(91, &folder.file("text.txt", b"text")));
        for _ in 0..2 {
            let job = folder.engine().media.thumbnails(files.clone(), 128).unwrap();
            let mut ids: Vec<_> = std::iter::from_fn(|| job.next_blocking())
                .map(|(id, picture)| {
                    assert_eq!((picture.width, picture.height), (128, 64));
                    // Blue, green, red. The saved copy is a JPEG, so it is only nearly the same.
                    let near = picture.pixels[..3].iter().zip([10_u8, 20, 200]).all(|(a, b)| a.abs_diff(b) < 8);
                    assert!(near && picture.pixels[3] == 255, "{:?}", &picture.pixels[..4]);
                    id
                })
                .collect();
            ids.sort_unstable();
            assert_eq!(ids, (0..20).collect::<Vec<_>>());
        }
        assert_eq!(fs::read_dir(folder.path("data").join("thumbnails")).unwrap().count(), 20);
    }

    #[test]
    fn icons_come_for_folders_files_and_programs() {
        let folder = TestFolder::new();
        let inside = folder.path("folder.txt");
        fs::create_dir(&inside).unwrap();
        let text = folder.file("a.txt", b"a");
        // Not a real program, so it gets the icon of its kind.
        let program = folder.file("a.exe", b"a");
        let all = vec![(5, inside), (6, text), (7, program), (8, folder.path("gone.txt"))];
        let job = folder.engine().media.icons(all, 32).unwrap();
        let icons: Vec<_> = std::iter::from_fn(|| job.next_blocking()).collect();
        assert_eq!(icons.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [5, 6, 7, 8]);
        assert_ne!(icons[0].1, icons[1].1);
        assert_eq!(icons[1].1, icons[3].1);
    }

    #[test]
    fn a_cancelled_job_stops_waiting_for_its_turn() {
        let slots = Slots::new(1);
        let (cancel, other) = (Cancel::default(), Cancel::default());
        let held = slots.take(&cancel);
        thread::scope(|scope| {
            let (sender, stopped) = mpsc::channel();
            let (slots, waiting) = (&slots, &other);
            scope.spawn(move || sender.send(slots.take(waiting).is_none()).unwrap());
            assert!(stopped.recv_timeout(Duration::from_millis(60)).is_err());
            other.stop();
            assert!(stopped.recv_timeout(Duration::from_secs(2)).unwrap());
        });
        drop(held);
        assert!(slots.take(&cancel).is_some());
    }

    #[test]
    fn dropping_the_job_stops_the_thumbnails() {
        let folder = TestFolder::new();
        let path = folder.file("a.bmp", &bmp(1500, 1500, [1, 2, 3]));
        // Another date for each, so that no saved copy is used.
        let day = |id| std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(id);
        let files = (0..400).map(|id| Wanted { modified: Some(day(id)), ..wanted(0, &path) }).collect();
        let engine = folder.engine();
        let job = engine.media.thumbnails(files, 256).unwrap();
        assert!(job.next_blocking().is_some());
        drop(job);
        // All places are free again long before 400 pictures are made.
        let free = || *engine.media.0.picture_slots.free.lock().unwrap() == super::super::PICTURE_WORKERS;
        assert!((0..200).any(|_| {
            thread::sleep(Duration::from_millis(10));
            free()
        }));
        assert!(fs::read_dir(folder.path("data").join("thumbnails")).unwrap().count() < 400);
    }
}
