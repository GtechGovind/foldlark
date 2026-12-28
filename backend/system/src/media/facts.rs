//! What a picture says about itself, without unpacking it.

use super::{MediaError, file::open_shared, picture::imaging};
use std::{
    os::windows::io::AsRawHandle,
    path::Path,
    time::{Duration, SystemTime},
};
use windows::{
    Win32::{
        Graphics::Imaging::{IWICBitmapFrameDecode, WICDecodeMetadataCacheOnDemand},
        System::Com::StructuredStorage::{PROPVARIANT, PropVariantToFileTime},
        System::Variant::PSTF_UTC,
    },
    core::{PCWSTR, w},
};

/// Windows counts from 1601, in steps of 100 nanoseconds.
const STEPS_PER_SECOND: u64 = 10_000_000;
/// Seconds from 1601 to 1970.
const TO_1970: u64 = 11_644_473_600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PictureFacts {
    /// Bytes of the file.
    pub size: u64,
    /// Of the whole picture, the right way up.
    pub width: u32,
    pub height: u32,
    /// When the camera took it.
    pub taken: Option<SystemTime>,
}

/// Reads only the beginning of the file. One that is only in the cloud is not read.
pub fn picture_facts(path: &Path) -> Result<PictureFacts, MediaError> {
    Ok(read_facts(path, |_| ())?.0)
}

/// The same, with the name of the camera or phone.
pub fn photo_facts(path: &Path) -> Result<(PictureFacts, Option<String>), MediaError> {
    read_facts(path, |frame| {
        value(frame, w!("System.Photo.CameraModel"))
            .map(|name| name.to_string().trim().to_owned())
            .filter(|name| !name.is_empty())
    })
}

fn read_facts<T>(path: &Path, more: impl FnOnce(&IWICBitmapFrameDecode) -> T) -> Result<(PictureFacts, T), MediaError> {
    let file = open_shared(path)?;
    let size = file.metadata()?.len();
    let imaging = imaging()?;
    let handle = file.as_raw_handle() as usize;
    let (mut width, mut height) = (0, 0);
    // SAFETY: `file` stays open until this function returns, and both pointers are to locals.
    let frame = unsafe {
        let decoder = imaging.CreateDecoderFromFileHandle(handle, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        frame.GetSize(&mut width, &mut height)?;
        frame
    };
    // From 5 on, the camera was held upright.
    let turn = value(&frame, w!("System.Photo.Orientation")).and_then(|turn| u16::try_from(&turn).ok());
    if turn.is_some_and(|turn| (5..=8).contains(&turn)) {
        (width, height) = (height, width);
    }
    let taken = value(&frame, w!("System.Photo.DateTaken")).and_then(|taken| time(&taken));
    Ok((PictureFacts { size, width, height, taken }, more(&frame)))
}

/// `None` when the picture does not say.
fn value(frame: &IWICBitmapFrameDecode, name: PCWSTR) -> Option<PROPVARIANT> {
    let mut value = PROPVARIANT::default();
    // SAFETY: `value` is a valid empty value for Windows to fill, and it frees itself.
    unsafe { frame.GetMetadataQueryReader().ok()?.GetMetadataByName(name, &mut value) }.ok()?;
    Some(value)
}

/// `None` also for dates before 1970, which cameras write when their clock was never set.
fn time(value: &PROPVARIANT) -> Option<SystemTime> {
    // SAFETY: only reads `value`.
    let time = unsafe { PropVariantToFileTime(value, PSTF_UTC) }.ok()?;
    let steps = u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    let seconds = (steps / STEPS_PER_SECOND).checked_sub(TO_1970)?;
    SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(seconds))
}

#[cfg(test)]
#[path = "../../tests/unit/media/facts.rs"]
mod tests;
