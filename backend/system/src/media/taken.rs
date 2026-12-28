//! When a photo or a video was taken, on the clock of the camera.

use std::{
    io::Read,
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use backend_core::{
    items::Taken,
    preview::{is_media, taken_in_photo},
};
use windows::{
    Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        Storage::EnhancedStorage::{PKEY_Media_DateEncoded, PKEY_Photo_DateTaken},
        System::{
            Com::StructuredStorage::PropVariantToFileTime,
            Time::{
                FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
                TzSpecificLocalTimeToSystemTime,
            },
            Variant::PSTF_UTC,
        },
        UI::Shell::PropertiesSystem::{GPS_DEFAULT, IPropertyStore, SHGetPropertyStoreFromParsingName},
    },
    core::HSTRING,
};

use super::{MediaError, details::has_safe_handler, file::open_shared, use_com};
use crate::operations::shell_path;

/// Cameras write the date at the very start. More would make the first look at many photos slow.
const START: u64 = 8 * 1024;
/// Windows counts tenths of a microsecond since 1601. This is 1970.
const BEFORE_1970: u64 = 11_644_473_600;
const TICKS: u64 = 10_000_000;

/// Who knows when a photo was taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TakenBy {
    /// The first bytes tell it, or nobody does.
    Start(Option<Taken>),
    /// Only [`taken_by_windows`] can tell. It takes much longer.
    Windows,
}

/// `None` when the file does not say. A file that is only in the cloud is not read.
///
/// `start` is where the bytes go, so that a caller with many photos needs only one.
pub fn photo_taken(path: &Path, start: &mut Vec<u8>) -> Result<Option<Taken>, MediaError> {
    Ok(match taken_by_start(path, start)? {
        TakenBy::Start(taken) => taken,
        TakenBy::Windows => taken_by_windows(path),
    })
}

/// The quick part of [`photo_taken`].
pub fn taken_by_start(path: &Path, start: &mut Vec<u8>) -> Result<TakenBy, MediaError> {
    let file = open_shared(path)?;
    start.clear();
    file.take(START).read_to_end(start)?;
    let taken = taken_in_photo(start);
    // Windows would find nothing more in a JPEG, and nothing at all in what is no picture and no video.
    let is_known = taken.is_some() || start.starts_with(&[0xff, 0xd8]) || !is_media(start);
    Ok(if is_known { TakenBy::Start(taken) } else { TakenBy::Windows })
}

/// Asks the part of Windows for this kind of file. A damaged file, or one that Windows cannot read here, has no date.
pub fn taken_by_windows(path: &Path) -> Option<Taken> {
    if !has_safe_handler(path) {
        return None;
    }
    use_com();
    let path = HSTRING::from(shell_path(path).ok()?.as_path());
    // SAFETY: the text lives through the call, and COM is ready on every thread.
    let store: IPropertyStore = unsafe { SHGetPropertyStoreFromParsingName(&path, None, GPS_DEFAULT) }.ok()?;
    [PKEY_Photo_DateTaken, PKEY_Media_DateEncoded].iter().find_map(|key| {
        // SAFETY: the key and the value live through the calls.
        let time = unsafe {
            let value = store.GetValue(key).ok().filter(|value| !value.is_empty())?;
            PropVariantToFileTime(&value, PSTF_UTC).ok()?
        };
        on_clock(time)
    })
}

/// What this PC's clock showed at `time`. `None` for times before there were such photos.
pub fn clock_at(time: SystemTime) -> Option<Taken> {
    let since = time.duration_since(UNIX_EPOCH).ok()?.as_secs();
    let ticks = since.checked_add(BEFORE_1970)?.checked_mul(TICKS)?;
    on_clock(FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 })
}

/// World time as this PC's clock shows it on that day. Videos without a date say 1904, which is no date.
fn on_clock(time: FILETIME) -> Option<Taken> {
    let (mut world, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    // SAFETY: all structures live through the calls.
    unsafe {
        FileTimeToSystemTime(&time, &mut world).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &world, &mut local).ok()?;
    }
    let [day, hour, minute, second] = [local.wDay, local.wHour, local.wMinute, local.wSecond].map(i64::from);
    backend_core::items::taken_at(local.wYear.into(), local.wMonth.into(), day, hour, minute, second)
}

/// The world time for a time on this PC's clock, with the summer time of that day.
pub fn time_of(taken: Taken) -> Option<SystemTime> {
    let ticks = (u64::try_from(taken).ok()? + BEFORE_1970) * TICKS;
    let shown = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut local, mut world, mut time) = (SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
    // SAFETY: all structures live through the calls.
    unsafe {
        FileTimeToSystemTime(&shown, &mut local).ok()?;
        TzSpecificLocalTimeToSystemTime(None, &local, &mut world).ok()?;
        SystemTimeToFileTime(&world, &mut time).ok()?;
    }
    let ticks = u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    Some(UNIX_EPOCH + Duration::from_secs((ticks / TICKS).checked_sub(BEFORE_1970)?))
}

#[cfg(test)]
#[path = "../../tests/unit/media/taken.rs"]
mod tests;
