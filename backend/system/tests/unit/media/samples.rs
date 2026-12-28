//! Test help: a folder that removes itself, and sample pictures made by Windows' own encoders.

use super::{Pixels, picture};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};
use windows::{
    Win32::{
        Foundation::GENERIC_WRITE,
        Graphics::Imaging::*,
        System::Com::StructuredStorage::{IPropertyBag2, PROPBAG2, PROPVARIANT},
        System::Variant::VARIANT,
    },
    core::{GUID, HSTRING, PWSTR, Result, w},
};

/// A new folder under the system's temp folder, removed at the end of the test.
pub struct TestFolder(PathBuf);

impl TestFolder {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("media-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

/// A picture whose quarters are red, green, blue and white, in reading order.
pub fn quarters(width: u32, height: u32) -> Pixels {
    let pixels = (0..height).flat_map(|y| (0..width).map(move |x| (x * 2 >= width, y * 2 >= height)));
    let rgba = pixels.flat_map(|place| match place {
        (false, false) => [255, 0, 0, 255],
        (true, false) => [0, 255, 0, 255],
        (false, true) => [0, 0, 255, 255],
        (true, true) => [255, 255, 255, 255],
    });
    Pixels { width, height, rgba: rgba.collect() }
}

/// The colour in the middle of each quarter, as letters in reading order.
pub fn seen(pixels: &Pixels) -> String {
    let (width, height) = (pixels.width as usize, pixels.height as usize);
    [(1, 1), (3, 1), (1, 3), (3, 3)]
        .into_iter()
        .map(|(x, y)| {
            let at = (y * height / 4 * width + x * width / 4) * 4;
            let bright = |colour: usize| pixels.rgba[at + colour] > 128;
            match (bright(0), bright(1), bright(2)) {
                (true, false, false) => 'r',
                (false, true, false) => 'g',
                (false, false, true) => 'b',
                (true, true, true) => 'w',
                _ => '?',
            }
        })
        .collect()
}

/// Who took the pictures that are not upright.
pub const CAMERA: &str = "Pocket 7";

/// Writes a picture. `orientation` is the camera's rotation, `method` picks HEIC (2) or AVIF (3).
pub fn encode(path: &Path, container: GUID, pixels: &Pixels, orientation: u16, method: u8) -> Result<()> {
    let imaging = picture::imaging().unwrap();
    // SAFETY: test code with locals that outlive every call.
    unsafe {
        let stream = imaging.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(path), GENERIC_WRITE.0)?;
        let encoder = imaging.CreateEncoder(&container, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let (mut frame, mut options): (Option<IWICBitmapFrameEncode>, Option<IPropertyBag2>) = (None, None);
        encoder.CreateNewFrame(&mut frame, &mut options)?;
        let (frame, options) = (frame.unwrap(), options.unwrap());
        if method != 0 {
            let name = PWSTR(w!("HeifCompressionMethod").as_ptr().cast_mut());
            options.Write(1, &PROPBAG2 { pstrName: name, ..Default::default() }, &VARIANT::from(method))?;
        }
        frame.Initialize(&options)?;
        frame.SetSize(pixels.width, pixels.height)?;
        let mut format = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut format)?;
        if orientation != 1 {
            let writer = frame.GetMetadataQueryWriter()?;
            writer.SetMetadataByName(w!("System.Photo.Orientation"), &PROPVARIANT::from(orientation))?;
            // HEIC and AVIF take only the first of them.
            let _ = writer.SetMetadataByName(w!("System.Photo.CameraModel"), &PROPVARIANT::from(CAMERA));
        }
        let (width, rgba) = (pixels.width, &GUID_WICPixelFormat32bppRGBA);
        let source = imaging.CreateBitmapFromMemory(width, pixels.height, rgba, width * 4, &pixels.rgba)?;
        frame.WriteSource(&WICConvertBitmapSource(&format, &source)?, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()
    }
}

/// One frame of one red pixel, then one of a blue pixel.
pub const GIF: &[u8] = b"GIF89a\x01\0\x01\0\x80\0\0\xFF\0\0\0\0\xFF,\0\0\0\0\
      \x01\0\x01\0\0\x02\x02D\x01\0,\0\0\0\0\x01\0\x01\0\0\x02\x02L\x01\
      \0;";

/// The four quarters, 64 by 32. Windows cannot write WebP, so the file is here.
pub const WEBP: &[u8] = b"RIFF\x80\x00\x00\x00WEBPVP8\x20t\x00\x00\x00\x10\x06\x00\x9D\x01*\
      @\x00\x20\x00>]$\x8DE\xA3\xA2!\x1B\xF4\x008\x05\xC4\xB2\x00_\xB8\xE0\x7F\x00\xFC\
      \x00\xD8Y\xE0\x1F\x86\xFF\xAE\x9D\x0A\xBA\x05\xDD\xCF\xD8\xEC\xEF\xB0\xCC\xAE\x7Fu\x82\xBA@\x00\
      \xFE\xF1K\x9A\xC4\x83w\x22\x22/i\x80\xB3\xEEz(\x07\x9B\xD6\xF8\x8F6\xF8\xB2=\x03\
      \xA1\xFE\xE0L8bjU\xCA\xC4)\x5CC;\xAC\x0F\xFFt-\xEB\xD5'\xCEQ\x1D\xC3\
      M\xDE\xB8\xA5@\x00";

/// The same picture. Not every PC can write AVIF, so the file is here.
pub const AVIF: &[u8] = b"\x00\x00\x00\x1Cftypavif\x00\x00\x00\x00avifmif1mi\
      af\x00\x00\x00\xF4meta\x00\x00\x00\x00\x00\x00\x00!hdlr\x00\x00\x00\x00\
      \x00\x00\x00\x00pict\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x0Ep\
      itm\x00\x00\x00\x00\x00\x01\x00\x00\x00\x1Eiloc\x00\x00\x00\x00D\x00\x00\x01\x00\
      \x01\x00\x00\x00\x01\x00\x00\x01\x18\x00\x00\x00R\x00\x00\x00#iinf\x00\x00\x00\x00\x00\
      \x01\x00\x00\x00\x15infe\x02\x00\x00\x00\x00\x01\x00\x00av01\x00\x00\x00\x00x\
      iprp\x00\x00\x00Yipco\x00\x00\x00\x14ispe\x00\x00\x00\x00\x00\x00\
      \x00@\x00\x00\x00\x20\x00\x00\x00\x10pixi\x00\x00\x00\x00\x03\x08\x08\x08\x00\x00\x00\x1A\
      av1C\x81\x00\x0C\x00\x0A\x0C\x00\x00\x00\x02\xA7\xFF\x00h\x80\x86\x80\x82\x00\x00\x00\x13\
      colrnclx\x00\x01\x00\x0D\x00\x01\x00\x00\x00\x00\x17ipma\x00\x00\x00\
      \x00\x00\x00\x00\x01\x00\x01\x04\x01\x02\x83\x04\x00\x00\x00Zmdat\x0A\x0C\x00\x00\x00\x02\
      \xA7\xFF\x00h\x80\x86\x80\x822B\x10J\x00\x08\x20\x82\x10\x00\x20\xEB\xA1\xB6\xBF`[\xC0\
      \xEE\xAA\xFE\xE5Bq\x05\xC7\xD3JT~\xDFQV\xC6\x15\xF6)oC\x8A=W\xD2|\
      i*wp\x96\x99O\xFEo\x206Q$\xEF@\xA7\xDB$4\x88\x5C\x138\xF8";
