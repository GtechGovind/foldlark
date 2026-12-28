//! Makes a new picture file from another one: smaller, turned, of another kind or without private details.

use std::{os::windows::io::AsRawHandle, path::Path};

use backend_core::operations::pictures::{PictureChange, PictureFormat, Turn};
use windows::{
    Win32::{
        Graphics::Imaging::*,
        System::Com::{
            IStream, STREAM_SEEK_SET,
            StructuredStorage::{IPropertyBag2, PROPBAG2, PROPVARIANT},
        },
        System::Variant::VARIANT,
        UI::Shell::SHCreateMemStream,
    },
    core::{GUID, Interface, PCWSTR, PWSTR, w},
};

use super::{
    MediaError,
    file::open_shared,
    picture::{
        MAX_SOURCE_PIXELS, builtin_is_damaged, copy, fit, imaging, orientation, picture_error, size_of, transform,
    },
};

/// Hard to tell from the original, at a fraction of the size of 100.
const JPEG_QUALITY: f32 = 0.92;
/// What another kind of file can keep. Within one kind everything is kept.
const DETAILS: [PCWSTR; 7] = [
    w!("System.Photo.DateTaken"),
    w!("System.Photo.CameraModel"),
    w!("System.Photo.CameraManufacturer"),
    w!("System.Title"),
    w!("System.Author"),
    w!("System.Copyright"),
    w!("System.Keywords"),
];

/// The bytes of the new file. `None` when it would be the same picture again.
///
/// The picture is upright afterwards, however the camera was held.
pub fn convert_picture(
    path: &Path,
    change: &PictureChange,
    stopped: &dyn Fn() -> bool,
) -> Result<Option<Vec<u8>>, MediaError> {
    let file = open_shared(path)?;
    let imaging = imaging()?;
    let handle = file.as_raw_handle() as usize;
    // SAFETY: `file` stays open until this function returns, and nothing that reads from it leaves here.
    unsafe {
        let decoder = imaging
            .CreateDecoderFromFileHandle(handle, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .map_err(|error| builtin_is_damaged(path, picture_error(error)))?;
        // Of an animation or a scan with pages, only the first picture would be left.
        if decoder.GetFrameCount().map_err(picture_error)? != 1 {
            return Err(MediaError::ManyPictures);
        }
        let frame = decoder.GetFrame(0).map_err(picture_error)?;
        let old = decoder.GetContainerFormat()?;
        let new = match change.format {
            Some(format) => container(format),
            None if [
                GUID_ContainerFormatJpeg,
                GUID_ContainerFormatPng,
                GUID_ContainerFormatTiff,
                GUID_ContainerFormatBmp,
            ]
            .contains(&old) =>
            {
                old
            }
            // Windows can read it, but not write it.
            None => return Err(MediaError::NoCodec),
        };
        let (width, height) = size_of(&frame)?;
        if u64::from(width) * u64::from(height) > MAX_SOURCE_PIXELS {
            return Err(MediaError::TooLarge);
        }
        let size = fit(width, height, change.longest.unwrap_or(u32::MAX));
        let turns = turns(orientation(&frame), change.turn);
        let is_same = size == (width, height) && turns.is_empty() && old == new;
        if is_same && !change.without_details {
            return Ok(None);
        }
        let source = prepare(&imaging, &frame, size, &turns, new, stopped)?;
        if stopped() {
            return Err(MediaError::Stopped);
        }
        let details = if change.without_details { Details::None } else { Details::Of(&frame, old == new) };
        write(&imaging, &frame, &source, new, details).map(Some)
    }
}

fn container(format: PictureFormat) -> GUID {
    match format {
        PictureFormat::Jpeg => GUID_ContainerFormatJpeg,
        PictureFormat::Png => GUID_ContainerFormatPng,
        PictureFormat::Tiff => GUID_ContainerFormatTiff,
    }
}

/// First as the camera was held, then as the user wants it.
fn turns(held: u16, turn: Turn) -> Vec<WICBitmapTransformOptions> {
    let turn = match turn {
        Turn::None => WICBitmapTransformRotate0,
        Turn::Right => WICBitmapTransformRotate90,
        Turn::Half => WICBitmapTransformRotate180,
        Turn::Left => WICBitmapTransformRotate270,
    };
    [transform(held), turn].into_iter().filter(|turn| *turn != WICBitmapTransformRotate0).collect()
}

/// The new pixels, in a format that `container` can take.
///
/// # Safety
/// The file of `frame` must stay open while the result is used.
unsafe fn prepare(
    imaging: &IWICImagingFactory,
    frame: &IWICBitmapFrameDecode,
    (width, height): (u32, u32),
    turns: &[WICBitmapTransformOptions],
    container: GUID,
    stopped: &dyn Fn() -> bool,
) -> Result<IWICBitmapSource, MediaError> {
    let mut source: IWICBitmapSource = frame.cast()?;
    // SAFETY: every object is alive, and every pointer is to a local that outlives the call.
    unsafe {
        let format = Format::of(imaging, &source)?;
        if (width, height) != size_of(&source)? {
            // See-through pixels must not darken the edges, and a list of colours cannot be mixed.
            let mixed = match (format.is_deep, format.is_see_through) {
                (true, _) => GUID_WICPixelFormat64bppPRGBA,
                (false, true) => GUID_WICPixelFormat32bppPBGRA,
                (false, false) => GUID_WICPixelFormat24bppBGR,
            };
            source = WICConvertBitmapSource(&mixed, &source).map_err(picture_error)?;
            let scaler = imaging.CreateBitmapScaler()?;
            scaler.Initialize(&source, width, height, WICBitmapInterpolationModeFant).map_err(picture_error)?;
            source = scaler.cast()?;
        }
        if format.is_see_through && container == GUID_ContainerFormatJpeg {
            source = on_white(imaging, &source, stopped)?;
        }
        for turn in turns {
            // Turning reads the picture sideways, so it needs all of it in memory.
            let all = imaging.CreateBitmapFromSource(&source, WICBitmapCacheOnLoad).map_err(picture_error)?;
            let turned = imaging.CreateBitmapFlipRotator()?;
            turned.Initialize(&all, *turn).map_err(picture_error)?;
            source = turned.cast()?;
        }
    }
    Ok(source)
}

/// JPEG has no see-through pixels. Without this they would get whatever colour is left in them, often black.
///
/// # Safety
/// As for [`prepare`].
unsafe fn on_white(
    imaging: &IWICImagingFactory,
    source: &IWICBitmapSource,
    stopped: &dyn Fn() -> bool,
) -> Result<IWICBitmapSource, MediaError> {
    // SAFETY: `copy` gets 4 bytes for each pixel, and Windows copies `rgb` before the call returns.
    unsafe {
        let pixels =
            copy(&WICConvertBitmapSource(&GUID_WICPixelFormat32bppRGBA, source).map_err(picture_error)?, stopped)?;
        let on_white = |pixel: &[u8; 4]| {
            let alpha = u32::from(pixel[3]);
            [pixel[2], pixel[1], pixel[0], 0]
                .map(|part| ((u32::from(part) * alpha + 255 * (255 - alpha) + 127) / 255) as u8)
        };
        let bgr: Vec<u8> = pixels.rgba.as_chunks().0.iter().flat_map(on_white).collect();
        let (width, format) = (pixels.width, &GUID_WICPixelFormat32bppBGR);
        Ok(imaging.CreateBitmapFromMemory(width, pixels.height, format, width * 4, &bgr)?.cast()?)
    }
}

struct Format {
    is_deep: bool,
    is_see_through: bool,
}

impl Format {
    fn of(imaging: &IWICImagingFactory, source: &IWICBitmapSource) -> Result<Self, MediaError> {
        // SAFETY: plain questions about a known format.
        unsafe {
            let format = source.GetPixelFormat().map_err(picture_error)?;
            let info: IWICPixelFormatInfo2 = imaging.CreateComponentInfo(&format)?.cast()?;
            Ok(Self {
                is_deep: info.GetBitsPerPixel()? > 8 * info.GetChannelCount()?,
                is_see_through: info.SupportsTransparency()?.as_bool(),
            })
        }
    }
}

enum Details<'a> {
    None,
    /// Those of this picture, and whether the new file is of the same kind.
    Of(&'a IWICBitmapFrameDecode, bool),
}

/// # Safety
/// The file of `old` and `source` must stay open during the call.
unsafe fn write(
    imaging: &IWICImagingFactory,
    old: &IWICBitmapFrameDecode,
    source: &IWICBitmapSource,
    container: GUID,
    details: Details,
) -> Result<Vec<u8>, MediaError> {
    // SAFETY: every object is alive, and every pointer is to a local that outlives the call.
    unsafe {
        let stream = SHCreateMemStream(None).ok_or(MediaError::Windows)?;
        let encoder = imaging.CreateEncoder(&container, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let (mut frame, mut options): (Option<IWICBitmapFrameEncode>, Option<IPropertyBag2>) = (None, None);
        encoder.CreateNewFrame(&mut frame, &mut options)?;
        let (frame, options) = (frame.ok_or(MediaError::Windows)?, options.ok_or(MediaError::Windows)?);
        if container == GUID_ContainerFormatJpeg {
            let name = PWSTR(w!("ImageQuality").as_ptr().cast_mut());
            options.Write(1, &PROPBAG2 { pstrName: name, ..Default::default() }, &VARIANT::from(JPEG_QUALITY))?;
        }
        frame.Initialize(&options)?;
        let (width, height) = size_of(source)?;
        frame.SetSize(width, height)?;
        let (mut across, mut down) = (0., 0.);
        old.GetResolution(&mut across, &mut down).map_err(picture_error)?;
        // Some files do not say how many pixels an inch has.
        if across > 0. && down > 0. {
            frame.SetResolution(across, down)?;
        }
        let was = source.GetPixelFormat().map_err(picture_error)?;
        // Windows picks the nearest one that this kind of file has.
        let mut format = was;
        frame.SetPixelFormat(&mut format)?;
        // Colours for a printer have a profile of their own, which means nothing for red, green and blue.
        if is_for_print(&old.GetPixelFormat().map_err(picture_error)?) == is_for_print(&format) {
            keep_profile(imaging, old, &frame)?;
        }
        if let Details::Of(old, is_same_kind) = details {
            keep_details(old, &frame, is_same_kind)?;
        }
        let pixels = if format == was {
            source.clone()
        } else {
            WICConvertBitmapSource(&format, source).map_err(picture_error)?
        };
        frame.WriteSource(&pixels, std::ptr::null()).map_err(picture_error)?;
        frame.Commit().map_err(picture_error)?;
        encoder.Commit()?;
        read_all(&stream)
    }
}

fn is_for_print(format: &GUID) -> bool {
    let known = [GUID_WICPixelFormat32bppCMYK, GUID_WICPixelFormat64bppCMYK, GUID_WICPixelFormat40bppCMYKAlpha];
    known.contains(format) || *format == GUID_WICPixelFormat80bppCMYKAlpha
}

/// Without its profile, a picture has other colours.
///
/// # Safety
/// Both frames must be alive.
unsafe fn keep_profile(
    imaging: &IWICImagingFactory,
    old: &IWICBitmapFrameDecode,
    new: &IWICBitmapFrameEncode,
) -> Result<(), MediaError> {
    // SAFETY: the list has room for as many as Windows says there are.
    unsafe {
        let mut count = 0;
        // Some kinds of file have no profiles at all, and then this is an error.
        if old.GetColorContexts(&mut [], &mut count).is_err() || count == 0 {
            return Ok(());
        }
        let mut profiles = Vec::new();
        for _ in 0..count {
            profiles.push(Some(imaging.CreateColorContext()?));
        }
        old.GetColorContexts(&mut profiles, &mut count).map_err(picture_error)?;
        new.SetColorContexts(&profiles).or_else(|error| {
            if error.code() == windows::Win32::Foundation::WINCODEC_ERR_UNSUPPORTEDOPERATION {
                Ok(())
            } else {
                Err(error)
            }
        })?;
    }
    Ok(())
}

/// # Safety
/// Both frames must be alive.
unsafe fn keep_details(
    old: &IWICBitmapFrameDecode,
    new: &IWICBitmapFrameEncode,
    is_same_kind: bool,
) -> Result<(), MediaError> {
    // SAFETY: every value is a local that frees itself.
    unsafe {
        // Kinds without details, such as BMP, have no reader or writer for them.
        if is_same_kind
            && let (Ok(reader), Ok(writer)) =
                (old.cast::<IWICMetadataBlockReader>(), new.cast::<IWICMetadataBlockWriter>())
        {
            writer.InitializeFromBlockReader(&reader).map_err(picture_error)?;
        }
        let Ok(writer) = new.GetMetadataQueryWriter() else { return Ok(()) };
        if is_same_kind {
            // The pixels are upright now, and the small picture inside still looks as before. Each is missing in
            // many files, and then there is nothing to change.
            if old.GetMetadataQueryReader().is_ok_and(|reader| {
                reader.GetMetadataByName(w!("System.Photo.Orientation"), &mut PROPVARIANT::default()).is_ok()
            }) {
                writer.SetMetadataByName(w!("System.Photo.Orientation"), &PROPVARIANT::from(1u16))?;
            }
            let _ = writer.RemoveMetadataByName(w!("/app1/thumb"));
            return Ok(());
        }
        let Ok(reader) = old.GetMetadataQueryReader() else { return Ok(()) };
        for name in DETAILS {
            let mut value = PROPVARIANT::default();
            if reader.GetMetadataByName(name, &mut value).is_ok() {
                // PNG has no place for some of them.
                let _ = writer.SetMetadataByName(name, &value);
            }
        }
    }
    Ok(())
}

pub(super) fn read_all(stream: &IStream) -> Result<Vec<u8>, MediaError> {
    let mut bytes = Vec::new();
    let mut part = vec![0; 1 << 20];
    // SAFETY: `part` has room for as many bytes as we ask for.
    unsafe {
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        loop {
            let mut got = 0;
            stream.Read(part.as_mut_ptr().cast(), part.len() as u32, Some(&mut got)).ok()?;
            if got == 0 {
                return Ok(bytes);
            }
            bytes.extend_from_slice(&part[..got as usize]);
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/media/convert.rs"]
mod tests;
