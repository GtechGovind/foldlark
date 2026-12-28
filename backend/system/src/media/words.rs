//! Reads the text in a picture with Windows' own reader. Nothing leaves this PC.

use std::path::Path;

use backend_core::preview::line_of;
use windows::{
    Globalization::Language,
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::{OcrEngine, OcrResult},
    Storage::Streams::DataWriter,
    core::HSTRING,
};

use super::{MediaError, load_picture, use_com};
use crate::shell::languages;

/// Enough for a page with small letters. More only takes longer.
const EDGE: u32 = 4000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PictureText {
    /// Line by line.
    pub text: String,
    /// Languages of the user that Windows cannot read here, by their name.
    pub missing: Vec<String>,
}

/// Reads with the first language of the user that Windows can read. This can take some seconds.
pub fn picture_text(path: &Path, stopped: &dyn Fn() -> bool) -> Result<PictureText, MediaError> {
    use_com();
    let missing: Vec<String> = languages().iter().filter_map(|tag| missing_name(tag)).collect();
    // There is none when Windows can read no language of the user.
    let Ok(engine) = OcrEngine::TryCreateFromUserProfileLanguages() else {
        return Ok(PictureText { text: String::new(), missing });
    };
    let longest = OcrEngine::MaxImageDimension()?.min(EDGE);
    let mut picture = load_picture(path, longest, stopped)?;
    for pixel in picture.rgba.as_chunks_mut::<4>().0 {
        // The reader wants blue first, and see-through places would be black.
        let [red, green, blue, solid] = *pixel;
        let on_white = |color: u8| {
            let (color, solid) = (u32::from(color), u32::from(solid));
            ((color * solid + 255 * (255 - solid)) / 255) as u8
        };
        *pixel = [on_white(blue), on_white(green), on_white(red), 255];
    }
    if stopped() {
        return Err(MediaError::Stopped);
    }
    let writer = DataWriter::new()?;
    writer.WriteBytes(&picture.rgba)?;
    let (width, height) = (picture.width as i32, picture.height as i32);
    let bitmap =
        SoftwareBitmap::CreateCopyFromBuffer(&writer.DetachBuffer()?, BitmapPixelFormat::Bgra8, width, height)?;
    let found = engine.RecognizeAsync(&bitmap)?.join()?;
    if stopped() {
        return Err(MediaError::Stopped);
    }
    Ok(PictureText { text: text_of(&found)?, missing })
}

fn text_of(found: &OcrResult) -> windows::core::Result<String> {
    let mut lines = Vec::new();
    for line in found.Lines()? {
        let words = line.Words()?.into_iter().map(|word| Ok(word.Text()?.to_string_lossy()));
        let words = words.collect::<windows::core::Result<Vec<_>>>()?;
        lines.push(line_of(words.iter().map(String::as_str)));
    }
    Ok(lines.join("\r\n"))
}

/// The name of a language that Windows cannot read. `None` when it can, or does not know it.
fn missing_name(tag: &str) -> Option<String> {
    let language = Language::CreateLanguage(&HSTRING::from(tag)).ok()?;
    if OcrEngine::IsLanguageSupported(&language).ok()? {
        return None;
    }
    Some(language.DisplayName().ok()?.to_string_lossy())
}

#[cfg(test)]
#[path = "../../tests/unit/media/words.rs"]
mod tests;
