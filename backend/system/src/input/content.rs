//! A picture or a text that another app copied, as the content of a new file.

use windows::{
    Win32::System::{
        DataExchange::IsClipboardFormatAvailable,
        Ole::{CF_DIB, CF_UNICODETEXT},
    },
    core::w,
};

use super::{
    ClipboardError,
    clipboard::{Open, data},
    formats::{format_number, read_memory},
};
use crate::media::png_of_bitmap;

/// What a new file can be made of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    /// A PNG file.
    Picture(Vec<u8>),
    /// Text in UTF-8.
    Text(Vec<u8>),
}

/// What was read while the clipboard was open. Changing it into a file can wait until it is closed.
enum Raw {
    Png(Vec<u8>),
    Bitmap(Vec<u8>),
    Text(Vec<u8>),
}

/// Whether there is a picture or a text. This is quick and never waits.
pub fn has_content_on_clipboard() -> bool {
    let has = |format| {
        // SAFETY: takes a plain number.
        unsafe { IsClipboardFormatAvailable(format) }.is_ok()
    };
    has(CF_DIB.0.into()) || has(CF_UNICODETEXT.0.into()) || png().is_some_and(has)
}

/// The picture on the clipboard, or else the text. An app that answers slowly can make this wait.
pub fn content_on_clipboard() -> Result<Content, ClipboardError> {
    let raw = {
        let _open = Open::new().ok_or(ClipboardError::Busy)?;
        let read = |format: u32| data(format).and_then(read_memory);
        // Browsers give a PNG too, and only that one knows what is see-through.
        let picture = png().and_then(read).map(Raw::Png).or_else(|| read(CF_DIB.0.into()).map(Raw::Bitmap));
        picture.or_else(|| read(CF_UNICODETEXT.0.into()).map(Raw::Text)).ok_or(ClipboardError::NoFiles)?
    };
    match raw {
        Raw::Png(file) => Ok(Content::Picture(whole_png(file))),
        Raw::Bitmap(bitmap) => png_of_bitmap(&bitmap).map(Content::Picture).map_err(|_| ClipboardError::Failed),
        Raw::Text(text) => Ok(Content::Text(utf8(&text))),
    }
}

fn png() -> Option<u32> {
    format_number(w!("PNG")).ok().map(u32::from)
}

/// Shared memory can be a little larger than what is in it. A PNG says itself where it ends.
fn whole_png(mut file: Vec<u8>) -> Vec<u8> {
    const END: &[u8] = b"IEND\xae\x42\x60\x82";
    if let Some(at) = file.windows(END.len()).rposition(|part| part == END) {
        file.truncate(at + END.len());
    }
    file
}

/// The text up to its end mark. Half letters become a sign for "unknown".
fn utf8(text: &[u8]) -> Vec<u8> {
    let units = text.as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit));
    let units: Vec<u16> = units.take_while(|unit| *unit != 0).collect();
    String::from_utf16_lossy(&units).into_bytes()
}

#[cfg(test)]
#[path = "../../tests/unit/input/content.rs"]
mod tests;
