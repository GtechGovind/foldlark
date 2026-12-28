use super::{MediaError, Pixels, ThumbnailCache, cache, load_picture, picture};
use backend_core::logs::{Job, events};
use std::{
    path::PathBuf,
    time::{Duration, Instant, SystemTime},
};

/// Finished thumbnails wait this long for others, so the window draws once for many.
const BATCH: Duration = Duration::from_millis(16);

/// A picture file that needs a thumbnail. Size and date are the ones from the folder list.
#[derive(Clone, Debug)]
pub struct Wanted {
    pub path: PathBuf,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

/// One finished thumbnail. On an error the file icon is shown instead.
#[derive(Debug)]
pub struct Thumbnail {
    /// Its place in the list of wanted files.
    pub index: usize,
    pub result: Result<Pixels, MediaError>,
}

/// Makes thumbnails in the order given, so put the visible files first.
///
/// `longest` is part of the saved copy, so use a few fixed sizes while the user zooms.
/// One bad file never stops the others.
pub fn load_thumbnails(
    wanted: &[Wanted],
    longest: u32,
    cache: &ThumbnailCache,
    stopped: &dyn Fn() -> bool,
    on_batch: &mut dyn FnMut(Vec<Thumbnail>),
) {
    let job = Job::start(events::THUMBS_LOAD);
    if let Err(error) = picture::imaging() {
        return job.failed(error.code());
    }
    let mut loaded = 0;
    let mut batch = Vec::new();
    let mut last_sent = Instant::now();
    for (index, file) in wanted.iter().enumerate() {
        let result = load(file, longest, cache, stopped);
        if stopped() {
            // Dropping the job logs that it was cancelled.
            return;
        }
        loaded += u64::from(result.is_ok());
        batch.push(Thumbnail { index, result });
        if last_sent.elapsed() >= BATCH {
            on_batch(std::mem::take(&mut batch));
            last_sent = Instant::now();
        }
    }
    if !batch.is_empty() {
        on_batch(batch);
    }
    job.done(Some(loaded));
}

/// Only when it was made before, without touching the file.
pub fn saved_thumbnail(file: &Wanted, longest: u32, cache: &ThumbnailCache) -> Option<Pixels> {
    cache.load(cache::key(&file.path, file.size, file.modified, longest), longest)
}

/// Keeps a thumbnail that was made elsewhere. A full disk only means that it is made again next time.
pub fn save_thumbnail(file: &Wanted, longest: u32, cache: &ThumbnailCache, pixels: &Pixels) {
    let _ = cache.save(cache::key(&file.path, file.size, file.modified, longest), pixels);
}

fn load(file: &Wanted, longest: u32, cache: &ThumbnailCache, stopped: &dyn Fn() -> bool) -> Result<Pixels, MediaError> {
    let key = cache::key(&file.path, file.size, file.modified, longest);
    if let Some(saved) = cache.load(key, longest) {
        return Ok(saved);
    }
    let pixels = load_picture(&file.path, longest, stopped)?;
    // A full disk only means the thumbnail is made again next time.
    let _ = cache.save(key, &pixels);
    Ok(pixels)
}
