//! Makes a PNG file out of a bitmap in memory, as the clipboard has it.

use windows::Win32::{
    Graphics::Imaging::{GUID_ContainerFormatPng, WICBitmapEncoderNoCache, WICDecodeMetadataCacheOnDemand},
    System::Com::{STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET},
    UI::Shell::SHCreateMemStream,
};

use super::{MediaError, picture::imaging};

/// What a BMP file has in front of its bitmap.
const FILE_HEAD: usize = 14;
/// The smallest head of a bitmap that has all numbers read here.
const HEAD: usize = 40;
/// The colours are told by masks behind the head.
const MASKS: u32 = 3;

/// `bitmap` is a head, perhaps a list of colours, and then the pixels. Windows calls this a DIB.
pub(crate) fn png_of_bitmap(bitmap: &[u8]) -> Result<Vec<u8>, MediaError> {
    let file = as_file(bitmap).ok_or(MediaError::Damaged)?;
    let imaging = imaging()?;
    // SAFETY: `file` outlives the stream that reads it, and all pointers are to locals that outlive the calls.
    unsafe {
        let source = imaging.CreateStream()?;
        source.InitializeFromMemory(&file)?;
        let decoder = imaging.CreateDecoderFromStream(&source, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let picture = decoder.GetFrame(0)?;
        let target = SHCreateMemStream(None).ok_or(MediaError::Windows)?;
        let encoder = imaging.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&target, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or(MediaError::Windows)?;
        frame.Initialize(None)?;
        frame.WriteSource(&picture, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()?;
        let mut facts = STATSTG::default();
        target.Stat(&mut facts, STATFLAG_NONAME)?;
        let mut png = vec![0; usize::try_from(facts.cbSize).map_err(|_| MediaError::Windows)?];
        target.Seek(0, STREAM_SEEK_SET, None)?;
        let mut read = 0;
        let length = u32::try_from(png.len()).map_err(|_| MediaError::Windows)?;
        target.Read(png.as_mut_ptr().cast(), length, Some(&mut read)).ok()?;
        if read == length { Ok(png) } else { Err(MediaError::Windows) }
    }
}

/// Puts the head of a BMP file in front. It says where the pixels start. `None` when the numbers make no sense.
fn as_file(bitmap: &[u8]) -> Option<Vec<u8>> {
    let number = |at: usize| Some(u32::from_le_bytes(*bitmap.get(at..at + 4)?.first_chunk()?));
    let head = number(0)? as usize;
    let bits = number(12)? >> 16;
    let (kind, used) = (number(16)?, number(32)? as usize);
    let masks = if head == HEAD && kind == MASKS { 12 } else { 0 };
    let colors = if used == 0 && bits <= 8 { 1 << bits } else { used };
    let pixels = head.checked_add(masks)?.checked_add(colors.checked_mul(4)?)?;
    if head < HEAD || pixels > bitmap.len() {
        return None;
    }
    let size = |bytes: usize| u32::try_from(FILE_HEAD + bytes).ok().map(u32::to_le_bytes);
    Some([b"BM", &size(bitmap.len())?[..], &[0; 4], &size(pixels)?[..], bitmap].concat())
}

#[cfg(test)]
#[path = "../../tests/unit/media/convert.rs"]
mod tests;
