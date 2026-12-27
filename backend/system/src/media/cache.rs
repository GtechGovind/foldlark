use super::{MediaError, Pixels, load_picture, picture};
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io,
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::SystemTime,
};
use windows::{
    Win32::{Foundation::GENERIC_WRITE, Graphics::Imaging::*},
    core::HSTRING,
};

const ENDING: &str = "thumb";

/// Small copies of pictures on disk. Any thread may use it.
///
/// File names are hashes, so the folder does not tell which files the user has.
#[derive(Debug)]
pub struct ThumbnailCache {
    folder: PathBuf,
    limit: u64,
    used: Mutex<u64>,
}

impl ThumbnailCache {
    /// Uses `folder` for saved copies of together at most `limit` bytes, and makes it if needed.
    pub fn open(folder: &Path, limit: u64) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        let used = saved_copies(folder)?.iter().map(|copy| copy.size).sum();
        let cache = Self { folder: folder.to_owned(), limit, used: Mutex::new(used) };
        cache.add(0);
        Ok(cache)
    }

    /// The saved copy, if there is a good one.
    pub(super) fn load(&self, key: u64, longest: u32) -> Option<Pixels> {
        load_picture(&self.path(key), longest, &|| false).ok()
    }

    /// Saves a copy and removes the oldest ones when there is too much.
    pub(super) fn save(&self, key: u64, pixels: &Pixels) -> Result<(), MediaError> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        // Written under another name first, so nobody reads half a picture. If the app is closed
        // in between, the half stays unused and is removed when it is the oldest.
        let half = format!("{key:016x}-{}-{}.{ENDING}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let half = self.folder.join(half);
        let size = self.write_and_rename(&half, key, pixels).inspect_err(|_| {
            // The error itself is returned. A file left behind is removed when it is the oldest.
            let _ = fs::remove_file(&half);
        })?;
        self.add(size);
        Ok(())
    }

    fn write_and_rename(&self, half: &Path, key: u64, pixels: &Pixels) -> Result<u64, MediaError> {
        write(half, pixels)?;
        let size = fs::metadata(half)?.len();
        fs::rename(half, self.path(key))?;
        Ok(size)
    }

    fn path(&self, key: u64) -> PathBuf {
        self.folder.join(format!("{key:016x}.{ENDING}"))
    }

    fn add(&self, size: u64) {
        let mut used = self.used.lock().unwrap_or_else(PoisonError::into_inner);
        *used += size;
        if *used <= self.limit {
            return;
        }
        // Down to nine tenths, so the folder is not listed again for every new picture.
        let Ok(mut copies) = saved_copies(&self.folder) else { return };
        copies.sort_by_key(|copy| copy.saved);
        *used = copies.iter().map(|copy| copy.size).sum();
        for copy in copies {
            if *used <= self.limit / 10 * 9 {
                break;
            }
            // A copy that cannot be removed now is tried again next time.
            if fs::remove_file(&copy.path).is_ok() {
                *used -= copy.size;
            }
        }
    }
}

/// The name of a saved copy. It changes when the file, its date, its size or the wanted size does.
pub(super) fn key(path: &Path, size: u64, modified: Option<SystemTime>, longest: u32) -> u64 {
    // A new Rust version may change this hash. Then the copies are made again.
    let mut hasher = DefaultHasher::new();
    (path, size, modified, longest).hash(&mut hasher);
    hasher.finish()
}

struct SavedCopy {
    path: PathBuf,
    size: u64,
    saved: Option<SystemTime>,
}

fn saved_copies(folder: &Path) -> io::Result<Vec<SavedCopy>> {
    let copies = fs::read_dir(folder)?.flatten().filter_map(|entry| {
        let (path, details) = (entry.path(), entry.metadata().ok()?);
        let ours = details.is_file() && path.extension().is_some_and(|ending| ending == ENDING);
        ours.then(|| SavedCopy { path, size: details.len(), saved: details.modified().ok() })
    });
    Ok(copies.collect())
}

/// JPEG is small and quick. PNG is only used when parts are see-through.
fn write(path: &Path, pixels: &Pixels) -> Result<(), MediaError> {
    let opaque = pixels.rgba.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == u8::MAX);
    let (container, mut format) = if opaque {
        (GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR)
    } else {
        (GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA)
    };
    let imaging = picture::imaging()?;
    // SAFETY: all pointers are to locals that outlive the calls, and `rgba` holds
    // `height` rows of `width * 4` bytes.
    unsafe {
        let stream = imaging.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(path), GENERIC_WRITE.0)?;
        let encoder = imaging.CreateEncoder(&container, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or(MediaError::Windows)?;
        frame.Initialize(None)?;
        frame.SetSize(pixels.width, pixels.height)?;
        frame.SetPixelFormat(&mut format)?;
        let (width, height) = (pixels.width, pixels.height);
        let rgba = &GUID_WICPixelFormat32bppRGBA;
        let source = imaging.CreateBitmapFromMemory(width, height, rgba, width * 4, &pixels.rgba)?;
        frame.WriteSource(&WICConvertBitmapSource(&format, &source)?, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()?;
    }
    Ok(())
}
