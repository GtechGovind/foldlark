use super::{MediaError, file::open_shared, use_com};
use std::{fs::File, io::Read, os::windows::io::AsRawHandle, path::Path};
use windows::{
    Win32::{
        Foundation::{
            E_ACCESSDENIED, E_OUTOFMEMORY, WINCODEC_ERR_COMPONENTINITIALIZEFAILURE, WINCODEC_ERR_COMPONENTNOTFOUND,
        },
        Graphics::{
            Gdi::{HBITMAP, HPALETTE},
            Imaging::*,
        },
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, StructuredStorage::PROPVARIANT},
        UI::WindowsAndMessaging::HICON,
    },
    core::{HRESULT, Interface, w},
};

/// Bigger pictures are refused. Some codecs unpack the whole picture, here at most 1 GB.
pub(super) const MAX_SOURCE_PIXELS: u64 = 250_000_000;
/// The longest side we return, which keeps the result under 256 MB.
const MAX_SIDE: u32 = 8192;
/// Windows knows HEIC and AVIF, but the video codec inside them is a separate install.
/// This is MF_E_TOPO_CODEC_NOT_FOUND.
const VIDEO_CODEC_NOT_FOUND: HRESULT = HRESULT(0xC00D_5212_u32 as i32);
/// Bigger files are not taken into memory whole.
const MAX_FAR_FILE: u64 = 512 << 20;
/// Bytes read between two looks at `stopped`, small enough for a slow network.
const FAR_PART: u64 = 256 << 10;
/// Rows read between two looks at `stopped`.
const ROWS: u32 = 64;

/// A picture in memory: 4 bytes per pixel in the order red, green, blue, alpha, not premultiplied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Reads a picture file, turned the right way up, with its longest side at most `longest` pixels.
///
/// Small pictures keep their size. Of an animation it gives the first frame.
pub fn load_picture(path: &Path, longest: u32, stopped: &dyn Fn() -> bool) -> Result<Pixels, MediaError> {
    let file = open_shared(path)?;
    decode(&file, longest, stopped).map_err(|error| builtin_is_damaged(path, error))
}

/// Windows can always open some kinds, so an unknown content there means a broken file.
pub(super) fn builtin_is_damaged(path: &Path, error: MediaError) -> MediaError {
    if error == MediaError::NoCodec && has_built_in_codec(path) { MediaError::Damaged } else { error }
}

/// Like [`load_picture`], for a file that is far away: reads all of it first and tells `progress` how many
/// bytes are here. Windows would read it without a word and could not be stopped.
pub fn load_far_picture(
    path: &Path,
    longest: u32,
    stopped: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(u64),
) -> Result<Pixels, MediaError> {
    let mut file = open_shared(path)?;
    let size = file.metadata()?.len();
    if size > MAX_FAR_FILE {
        return load_picture(path, longest, stopped);
    }
    let mut bytes = Vec::with_capacity(size as usize);
    loop {
        if stopped() {
            return Err(MediaError::Stopped);
        }
        let got = (&mut file).take(FAR_PART).read_to_end(&mut bytes)?;
        progress(bytes.len() as u64);
        if (got as u64) < FAR_PART {
            break;
        }
    }
    drop(file);
    let imaging = imaging()?;
    // SAFETY: `bytes` outlives the stream and everything that reads from it.
    let frame = unsafe {
        let stream = imaging.CreateStream()?;
        stream.InitializeFromMemory(&bytes)?;
        imaging
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .and_then(|decoder| decoder.GetFrame(0))
    };
    let frame = frame.map_err(|error| builtin_is_damaged(path, picture_error(error)))?;
    read(&imaging, &frame.cast()?, longest, orientation(&frame), stopped)
}

/// The pixels of a bitmap made by the Windows shell, at most `longest` on its longest side.
pub(crate) fn from_shell_bitmap(bitmap: HBITMAP, longest: u32) -> Result<Pixels, MediaError> {
    let imaging = imaging()?;
    // SAFETY: the caller owns `bitmap`, and Windows copies it before the call returns.
    let source =
        unsafe { imaging.CreateBitmapFromHBITMAP(bitmap, HPALETTE::default(), WICBitmapUsePremultipliedAlpha) };
    read(&imaging, &source?.cast()?, longest, 1, &|| false)
}

/// The pixels of an icon, at most `longest` on its longest side.
pub(super) fn from_icon(icon: HICON, longest: u32) -> Result<Pixels, MediaError> {
    let imaging = imaging()?;
    // SAFETY: the caller owns `icon`, and Windows copies it before the call returns.
    let source = unsafe { imaging.CreateBitmapFromHICON(icon) }?;
    read(&imaging, &source.cast()?, longest, 1, &|| false)
}

pub(super) fn imaging() -> Result<IWICImagingFactory, MediaError> {
    use_com();
    // SAFETY: a plain request for a system object that `use_com` made ready.
    Ok(unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }?)
}

fn has_built_in_codec(path: &Path) -> bool {
    const ENDINGS: [&str; 7] = ["jpg", "jpeg", "png", "gif", "bmp", "tif", "tiff"];
    path.extension().is_some_and(|ending| ENDINGS.iter().any(|known| ending.eq_ignore_ascii_case(known)))
}

fn decode(file: &File, longest: u32, stopped: &dyn Fn() -> bool) -> Result<Pixels, MediaError> {
    let imaging = imaging()?;
    let handle = file.as_raw_handle() as usize;
    // SAFETY: `file` stays open until this function returns, and the decoder is gone by then.
    let frame = unsafe {
        imaging
            .CreateDecoderFromFileHandle(handle, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .and_then(|decoder| decoder.GetFrame(0))
    }
    .map_err(picture_error)?;
    let turn = orientation(&frame);
    read(&imaging, &frame.cast()?, longest, turn, stopped)
}

/// What Windows says about a file while reading it. Anything unexpected means the file is broken.
pub(super) fn picture_error(error: windows::core::Error) -> MediaError {
    match error.code() {
        // Windows Server names codecs that it does not have, and they fail to start.
        WINCODEC_ERR_COMPONENTNOTFOUND | WINCODEC_ERR_COMPONENTINITIALIZEFAILURE | VIDEO_CODEC_NOT_FOUND => {
            MediaError::NoCodec
        }
        E_ACCESSDENIED => MediaError::AccessDenied,
        E_OUTOFMEMORY => MediaError::TooLarge,
        _ => MediaError::Damaged,
    }
}

/// How the camera was held: 1 to 8 as cameras write it, 1 when nothing is written.
pub(super) fn orientation(frame: &IWICBitmapFrameDecode) -> u16 {
    let mut value = PROPVARIANT::default();
    // SAFETY: `value` is a valid empty value for Windows to fill, and it frees itself.
    let found = unsafe {
        frame.GetMetadataQueryReader().and_then(|r| r.GetMetadataByName(w!("System.Photo.Orientation"), &mut value))
    };
    found.and_then(|()| u16::try_from(&value)).unwrap_or(1)
}

/// Scales, turns and copies the pixels out. Nothing big is reserved before the sizes are checked.
fn read(
    imaging: &IWICImagingFactory,
    source: &IWICBitmapSource,
    longest: u32,
    turn: u16,
    stopped: &dyn Fn() -> bool,
) -> Result<Pixels, MediaError> {
    // SAFETY: every object is alive, and every pointer is to a local that outlives the call.
    unsafe {
        let (width, height) = size_of(source)?;
        if u64::from(width) * u64::from(height) > MAX_SOURCE_PIXELS {
            return Err(MediaError::TooLarge);
        }
        if stopped() {
            return Err(MediaError::Stopped);
        }
        let mut source = source.clone();
        let (new_width, new_height) = fit(width, height, longest);
        if (new_width, new_height) != (width, height) {
            // JPEG has no see-through parts, and Windows shrinks it much faster when it is asked
            // directly. The rest is prepared so that see-through pixels do not darken the edges.
            if source.GetPixelFormat().map_err(picture_error)? != GUID_WICPixelFormat24bppBGR {
                source = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPRGBA, &source).map_err(picture_error)?;
            }
            let scaler = imaging.CreateBitmapScaler()?;
            // Fant looks at every pixel, which a big step needs. For a small step the simpler way
            // looks the same and took 54 instead of 82 ms for a 12 megapixel photo.
            let mode =
                if new_width > width / 2 { WICBitmapInterpolationModeLinear } else { WICBitmapInterpolationModeFant };
            scaler.Initialize(&source, new_width, new_height, mode).map_err(picture_error)?;
            source = scaler.cast()?;
        }
        source = WICConvertBitmapSource(&GUID_WICPixelFormat32bppRGBA, &source).map_err(picture_error)?;
        let options = transform(turn);
        if options != WICBitmapTransformRotate0 {
            // Turning reads the picture sideways, so it needs all of it in memory.
            let all = imaging.CreateBitmapFromSource(&source, WICBitmapCacheOnLoad).map_err(picture_error)?;
            let turned = imaging.CreateBitmapFlipRotator()?;
            turned.Initialize(&all, options).map_err(picture_error)?;
            source = turned.cast()?;
        }
        copy(&source, stopped)
    }
}

/// # Safety
/// `source` must be a finished source of 4 bytes per pixel.
pub(super) unsafe fn copy(source: &IWICBitmapSource, stopped: &dyn Fn() -> bool) -> Result<Pixels, MediaError> {
    let (width, height) = size_of(source)?;
    let stride = width * 4;
    let mut rgba = vec![0; stride as usize * height as usize];
    for (part, rows) in rgba.chunks_mut((stride * ROWS) as usize).zip((0..).step_by(ROWS as usize)) {
        if stopped() {
            return Err(MediaError::Stopped);
        }
        let area = WICRect { X: 0, Y: rows, Width: width as i32, Height: (part.len() as u32 / stride) as i32 };
        // SAFETY: `part` holds exactly the rows of `area`.
        unsafe { source.CopyPixels(&area, stride, part) }.map_err(picture_error)?;
    }
    Ok(Pixels { width, height, rgba })
}

pub(super) fn size_of(source: &IWICBitmapSource) -> Result<(u32, u32), MediaError> {
    let (mut width, mut height) = (0, 0);
    // SAFETY: both pointers are to locals.
    unsafe { source.GetSize(&mut width, &mut height) }.map_err(picture_error)?;
    if width == 0 || height == 0 { Err(MediaError::Damaged) } else { Ok((width, height)) }
}

/// The size that fits in `longest` with the same shape. Never bigger than the original.
pub(super) fn fit(width: u32, height: u32, longest: u32) -> (u32, u32) {
    let side = width.max(height);
    let longest = longest.clamp(1, MAX_SIDE);
    if side <= longest {
        return (width, height);
    }
    let scale = |length: u32| {
        let rounded = (u64::from(length) * u64::from(longest) + u64::from(side) / 2) / u64::from(side);
        (rounded as u32).max(1)
    };
    (scale(width), scale(height))
}

pub(super) fn transform(orientation: u16) -> WICBitmapTransformOptions {
    let (turn, mirror) = match orientation {
        2 => (WICBitmapTransformRotate0, true),
        3 => (WICBitmapTransformRotate180, false),
        4 => (WICBitmapTransformRotate180, true),
        5 => (WICBitmapTransformRotate270, true),
        6 => (WICBitmapTransformRotate90, false),
        7 => (WICBitmapTransformRotate90, true),
        8 => (WICBitmapTransformRotate270, false),
        _ => (WICBitmapTransformRotate0, false),
    };
    if mirror { WICBitmapTransformOptions(turn.0 | WICBitmapTransformFlipHorizontal.0) } else { turn }
}
