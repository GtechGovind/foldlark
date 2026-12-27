//! Sound and video: unpacks a little at a time, whenever the app asks for more. So nothing runs while it is paused.

use std::sync::Once;

use plugin_api::viewer::{Answer, Played, SOUND_FRAME, SOUND_RATE};
use windows::{
    Win32::{Foundation::E_OUTOFMEMORY, Media::MediaFoundation::*, System::Com::StructuredStorage::PROPVARIANT},
    core::{Error, GUID, HRESULT, HSTRING, Result as WindowsResult},
};

use crate::{Fail, Picture, stream::Input};

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const SOUND: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
/// Windows counts in steps of 100 nanoseconds.
const SECOND: f64 = 10_000_000.;
/// A quarter of a second. Windows gives far smaller pieces, and each answer costs a little.
const SOUND_PART: usize = SOUND_RATE as usize / 4 * SOUND_FRAME;
/// Pictures passed over on the way to the wanted one. It is only a limit for broken files.
const MOST_SKIPPED: u32 = 5_000;
/// Moments without data in a row, as when a file says that a sound has a gap.
const MOST_GAPS: u32 = 10_000;

pub struct Media {
    reader: IMFSourceReader,
    seconds: f64,
    /// The size as it is shown, and how many quarter turns the picture needs for that.
    picture: Option<(u32, u32)>,
    turns: u8,
    has_sound: bool,
    /// The size that Windows makes now, before turning.
    size: (u32, u32),
    /// What is read and not given away yet.
    next_picture: Option<(f64, Picture)>,
    /// How far each has come, in seconds.
    at: (f64, f64),
    ended: (bool, bool),
}

// SAFETY: Windows' reader may be used from any thread, one at a time. It lies behind a lock.
unsafe impl Send for Media {}

/// What comes next, with its bytes.
pub struct Part {
    pub played: Played,
    pub picture: Option<Picture>,
    pub sound: Vec<u8>,
}

impl Media {
    pub fn open(input: Input, ending: &str) -> Result<Self, Fail> {
        static READY: Once = Once::new();
        READY.call_once(|| {
            // SAFETY: only numbers. If it fails, the next call into Windows does too, which is handled there.
            let _ = unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) };
        });
        Self::start(&input, ending).map_err(code)
    }

    fn start(input: &Input, ending: &str) -> WindowsResult<Self> {
        // SAFETY: every object is alive and every pointer is to a local.
        unsafe {
            let bytes = MFCreateMFByteStreamOnStream(&input.stream())?;
            // Some formats, such as MP3 without facts, are known by the name only.
            let facts: IMFAttributes = windows::core::Interface::cast(&bytes)?;
            facts.SetString(&MF_BYTESTREAM_ORIGIN_NAME, &HSTRING::from(format!("file.{ending}")))?;
            let mut options = None;
            MFCreateAttributes(&mut options, 1)?;
            let options = options.ok_or_else(Error::empty)?;
            options.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
            let reader = MFCreateSourceReaderFromByteStream(&bytes, &options)?;
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;

            let has_sound = has_stream(&reader, SOUND, &MFMediaType_Audio) && choose_sound(&reader).is_ok();
            let mut media = Self {
                seconds: length(&reader),
                picture: None,
                turns: 0,
                has_sound,
                size: (0, 0),
                next_picture: None,
                at: (0., 0.),
                ended: (true, !has_sound),
                reader,
            };
            // A cover in a sound file is a picture too, but nothing in it moves. Windows does not list it here.
            if has_stream(&media.reader, VIDEO, &MFMediaType_Video) {
                media.look_at_video()?;
            }
            if !has_sound && media.picture.is_none() {
                return Err(MF_E_TOPO_CODEC_NOT_FOUND.into());
            }
            Ok(media)
        }
    }

    pub fn facts(&self) -> Answer {
        Answer::Media { seconds: self.seconds, picture: self.picture, has_sound: self.has_sound }
    }

    fn look_at_video(&mut self) -> WindowsResult<()> {
        // SAFETY: the reader is alive and the pointers are to locals.
        unsafe {
            let kind = self.reader.GetNativeMediaType(VIDEO, 0)?;
            let both = |name: &GUID| kind.GetUINT64(name).map(|both| ((both >> 32) as u32, both as u32));
            let (width, height) = both(&MF_MT_FRAME_SIZE)?;
            // The points of some videos are wider than high.
            let (wide, high) =
                both(&MF_MT_PIXEL_ASPECT_RATIO).ok().filter(|shape| shape.0 > 0 && shape.1 > 0).unwrap_or((1, 1));
            let width = (u64::from(width) * u64::from(wide) / u64::from(high)).clamp(1, 1 << 15) as u32;
            let height = height.clamp(1, 1 << 15);
            self.turns = (kind.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or(0) / 90 % 4) as u8;
            self.ended.0 = false;
            self.picture = Some(if self.turns % 2 == 0 { (width, height) } else { (height, width) });
            // Says now, and not when it is played, whether Windows can unpack it.
            self.reader.SetStreamSelection(VIDEO, true)?;
            match self.choose_size(width.min(640), height.min(360)) {
                // The sound of a video is better than nothing.
                Err(_) if self.has_sound => {
                    self.reader.SetStreamSelection(VIDEO, false)?;
                    (self.picture, self.ended.0) = (None, true);
                    Ok(())
                }
                result => result,
            }
        }
    }

    /// Makes Windows give pictures of this size, before they are turned.
    fn choose_size(&mut self, width: u32, height: u32) -> WindowsResult<()> {
        if self.size == (width, height) {
            return Ok(());
        }
        // SAFETY: the reader is alive.
        unsafe {
            let kind = MFCreateMediaType()?;
            kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            kind.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            kind.SetUINT64(&MF_MT_FRAME_SIZE, u64::from(width) << 32 | u64::from(height))?;
            kind.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, 1 << 32 | 1)?;
            self.reader.SetCurrentMediaType(VIDEO, None, &kind)?;
        }
        self.size = (width, height);
        Ok(())
    }

    /// The next picture or some sound, whichever comes first. Pictures fit into `width` and `height`.
    pub fn next(&mut self, seek: Option<f64>, width: u32, height: u32, room: usize) -> Result<Part, Fail> {
        self.play(seek, width, height, room).map_err(code)
    }

    fn play(&mut self, seek: Option<f64>, width: u32, height: u32, room: usize) -> WindowsResult<Part> {
        if let Some((full_width, full_height)) = self.picture {
            let scale =
                (f64::from(width) / f64::from(full_width)).min(f64::from(height) / f64::from(full_height)).min(1.);
            // Even numbers, because colours are saved for two points together.
            let even = |side: u32| ((f64::from(side) * scale / 2.).round() as u32 * 2).max(2);
            let (wide, high) = (even(full_width), even(full_height));
            let (wide, high) = if self.turns % 2 == 0 { (wide, high) } else { (high, wide) };
            self.choose_size(wide, high)?;
        }
        if let Some(seconds) = seek {
            self.go_to(seconds)?;
        }
        if self.next_picture.is_none() && !self.ended.0 {
            self.next_picture = self.read_picture()?;
        }
        let mut part = Part { played: Played::default(), picture: None, sound: Vec::new() };
        // Sound first, because a gap in it is heard and a late picture is hardly seen.
        let picture_at = self.next_picture.as_ref().map(|next| next.0);
        let room = room.saturating_sub(width as usize * height as usize * 4) / SOUND_FRAME * SOUND_FRAME;
        while !self.ended.1 && part.sound.len() < SOUND_PART && picture_at.is_none_or(|at| self.at.1 <= at + 0.1) {
            let Some((at, sound)) = self.read_sound()? else { break };
            part.sound.extend(sound);
            part.sound.truncate(room);
            let start = part.played.sound.map_or(at, |sound| sound.0);
            part.played.sound = Some((start, part.sound.len() as u32));
        }
        if picture_at.is_some_and(|at| self.ended.1 || at <= self.at.1)
            && let Some((at, picture)) = self.next_picture.take()
        {
            part.played.picture = Some((at, picture.width, picture.height));
            part.picture = Some(picture);
        }
        part.played.is_end = self.ended.0 && self.ended.1 && self.next_picture.is_none();
        Ok(part)
    }

    fn go_to(&mut self, seconds: f64) -> WindowsResult<()> {
        let seconds = seconds.clamp(0., self.seconds.max(0.));
        let place = PROPVARIANT::from((seconds * SECOND) as i64);
        // SAFETY: the reader is alive and `place` outlives the call.
        unsafe { self.reader.SetCurrentPosition(&GUID::zeroed(), &place)? };
        (self.next_picture, self.at) = (None, (seconds, seconds));
        self.ended = (self.picture.is_none(), !self.has_sound);
        // Windows goes to the last whole picture before. Those until the wanted moment are passed over.
        let mut last = None;
        for _ in 0..MOST_SKIPPED {
            if self.ended.0 {
                break;
            }
            last = self.read_picture()?.or(last);
            if self.at.0 > seconds + 0.001 {
                break;
            }
        }
        self.next_picture = last.map(|(at, picture)| (at.max(seconds), picture));
        while !self.ended.1 {
            // Rarely more than a few parts, because sound can begin nearly anywhere.
            let Some((at, sound)) = self.read_sound()? else { break };
            if at + sound.len() as f64 / (SOUND_FRAME as u32 * SOUND_RATE) as f64 > seconds {
                break;
            }
        }
        Ok(())
    }

    /// The next piece of a stream: when, how long, and its bytes. `None` at the end.
    fn read(&self, stream: u32) -> WindowsResult<Option<(f64, f64, Vec<u8>)>> {
        for _ in 0..MOST_GAPS {
            let (mut flags, mut time, mut sample) = (0, 0, None);
            // SAFETY: the reader is alive and the pointers are to locals. The bytes are copied before the buffer
            // is closed.
            unsafe {
                self.reader.ReadSample(stream, 0, None, Some(&mut flags), Some(&mut time), Some(&mut sample))?;
                if let Some(sample) = sample {
                    let buffer = sample.ConvertToContiguousBuffer()?;
                    let (mut start, mut size) = (std::ptr::null_mut(), 0);
                    buffer.Lock(&mut start, None, Some(&mut size))?;
                    let bytes = std::slice::from_raw_parts(start, size as usize).to_vec();
                    buffer.Unlock()?;
                    let long = sample.GetSampleDuration().unwrap_or(0);
                    return Ok(Some((time as f64 / SECOND, long as f64 / SECOND, bytes)));
                }
            }
            if flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 | MF_SOURCE_READERF_ERROR.0) as u32 != 0 {
                return Ok(None);
            }
        }
        Ok(None)
    }

    fn read_picture(&mut self) -> WindowsResult<Option<(f64, Picture)>> {
        let Some((time, long, mut pixels)) = self.read(VIDEO)? else {
            self.ended.0 = true;
            return Ok(None);
        };
        let (width, height) = self.size;
        if pixels.len() < width as usize * height as usize * 4 {
            return Err(MF_E_INVALIDMEDIATYPE.into());
        }
        pixels.truncate(width as usize * height as usize * 4);
        // The fourth byte means nothing in a video.
        pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel[3] = 255);
        self.at.0 = time + long;
        Ok(Some((time, Picture { width, height, pixels }.turned(self.turns))))
    }

    fn read_sound(&mut self) -> WindowsResult<Option<(f64, Vec<u8>)>> {
        let Some((time, _, sound)) = self.read(SOUND)? else {
            self.ended.1 = true;
            return Ok(None);
        };
        self.at.1 = time + sound.len() as f64 / (SOUND_FRAME as f64 * f64::from(SOUND_RATE));
        Ok(Some((time, sound)))
    }
}

/// # Safety
/// `reader` must be alive.
unsafe fn has_stream(reader: &IMFSourceReader, stream: u32, wanted: &GUID) -> bool {
    // SAFETY: the caller promises that it is alive.
    unsafe { reader.GetNativeMediaType(stream, 0).and_then(|kind| kind.GetMajorType()) }
        .is_ok_and(|kind| kind == *wanted)
}

fn choose_sound(reader: &IMFSourceReader) -> WindowsResult<()> {
    // SAFETY: the reader is alive.
    unsafe {
        reader.SetStreamSelection(SOUND, true)?;
        let kind = MFCreateMediaType()?;
        kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        kind.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float)?;
        kind.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, SOUND_RATE)?;
        kind.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
        kind.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 32)?;
        kind.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, SOUND_FRAME as u32)?;
        kind.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, SOUND_FRAME as u32 * SOUND_RATE)?;
        reader.SetCurrentMediaType(SOUND, None, &kind).inspect_err(|_| {
            // A video without its sound is better than nothing.
            let _ = reader.SetStreamSelection(SOUND, false);
        })
    }
}

/// 0 when the file does not say it.
fn length(reader: &IMFSourceReader) -> f64 {
    let source = MF_SOURCE_READER_MEDIASOURCE.0 as u32;
    // SAFETY: the reader is alive.
    let length = unsafe { reader.GetPresentationAttribute(source, &MF_PD_DURATION) };
    length.ok().and_then(|length| u64::try_from(&length).ok()).map_or(0., |length| length as f64 / SECOND)
}

fn code(error: Error) -> Fail {
    /// Reading the head of something that is no video at all.
    const NOT_FOUND: HRESULT = HRESULT(0x8007_0002_u32 as i32);
    match error.code() {
        MF_E_TOPO_CODEC_NOT_FOUND | MF_E_INVALIDMEDIATYPE | MF_E_UNSUPPORTED_BYTESTREAM_TYPE | NOT_FOUND => {
            "no_media_codec"
        }
        E_OUTOFMEMORY => "too_much_memory",
        _ => "damaged",
    }
}
