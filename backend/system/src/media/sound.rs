//! Plays sound on the device that Windows uses for it now.

use windows::{
    Win32::{
        Media::Audio::{
            AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            IAudioClient, IAudioClock, IAudioRenderClient, IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX,
            eMultimedia, eRender,
        },
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree},
    },
    core::PWSTR,
};

use super::{MediaError, use_com};

/// The number of a format with floating point numbers.
const FLOAT: u16 = 3;
const CHANNELS: u16 = 2;
/// Windows' own steps of 100 nanoseconds: a fifth of a second. A busy PC does not make gaps then, and a new
/// volume is still heard at once.
const BUFFER: i64 = 2_000_000;

/// An open way to the speakers, for `f32` in two channels. It belongs to the thread that made it.
pub struct Speaker {
    client: IAudioClient,
    out: IAudioRenderClient,
    clock: IAudioClock,
    /// Frames that fit into Windows' memory.
    size: u32,
    device: String,
}

impl Speaker {
    /// Fails when there is no device, such as on a PC without speakers.
    pub fn open(rate: u32) -> Result<Self, MediaError> {
        use_com();
        const FRAME: u16 = CHANNELS * size_of::<f32>() as u16;
        let format = WAVEFORMATEX {
            wFormatTag: FLOAT,
            nChannels: CHANNELS,
            nSamplesPerSec: rate,
            nAvgBytesPerSec: rate * u32::from(FRAME),
            nBlockAlign: FRAME,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        // SAFETY: every object is alive, and `format` outlives the call that reads it.
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)?;
            let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let client: IAudioClient = device.Activate(CLSCTX_INPROC_SERVER, None)?;
            // Windows changes the rate and the number of channels to what the device wants.
            let options = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, options, BUFFER, 0, &format, None)?;
            let (out, clock, size) = (client.GetService()?, client.GetService()?, client.GetBufferSize()?);
            Ok(Self { client, out, clock, size, device: taken(device.GetId()?) })
        }
    }

    /// Whether Windows still plays on this device. Somebody may have plugged in headphones.
    pub fn is_current(&self) -> bool {
        let now = || -> windows::core::Result<String> {
            // SAFETY: every object is alive.
            unsafe {
                let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)?;
                Ok(taken(devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?.GetId()?))
            }
        };
        now().is_ok_and(|now| now == self.device)
    }

    /// How many frames can be written now.
    pub fn room(&self) -> Result<usize, MediaError> {
        // SAFETY: the client is alive.
        Ok((self.size - unsafe { self.client.GetCurrentPadding() }?.min(self.size)) as usize)
    }

    /// Adds frames after those written before. There must be [`Self::room`] for them.
    pub fn write(&self, frames: &[[f32; CHANNELS as usize]]) -> Result<(), MediaError> {
        if frames.is_empty() {
            return Ok(());
        }
        // SAFETY: Windows gives memory for exactly as many frames as we ask for, until it is released.
        unsafe {
            let memory = self.out.GetBuffer(frames.len() as u32)?;
            std::ptr::copy_nonoverlapping(frames.as_ptr().cast::<u8>(), memory, size_of_val(frames));
            self.out.ReleaseBuffer(frames.len() as u32, 0)?;
        }
        Ok(())
    }

    pub fn start(&self) -> Result<(), MediaError> {
        // SAFETY: the client is alive.
        Ok(unsafe { self.client.Start() }?)
    }

    /// Falls silent at once. What was written stays for the next [`Self::start`].
    pub fn stop(&self) -> Result<(), MediaError> {
        // SAFETY: the client is alive.
        Ok(unsafe { self.client.Stop() }?)
    }

    /// Forgets what was written, and begins to count anew. Only when it is stopped.
    pub fn clear(&self) -> Result<(), MediaError> {
        // SAFETY: the client is alive.
        Ok(unsafe { self.client.Reset() }?)
    }

    /// Seconds that were heard since it was opened or cleared.
    pub fn heard(&self) -> Result<f64, MediaError> {
        let mut position = 0;
        // SAFETY: the clock is alive and the pointer is to a local.
        let rate = unsafe {
            self.clock.GetPosition(&mut position, None)?;
            self.clock.GetFrequency()?
        };
        Ok(position as f64 / rate.max(1) as f64)
    }
}

/// Takes a text that Windows made for us.
fn taken(text: PWSTR) -> String {
    // SAFETY: Windows gives a text with a zero at its end, which is ours to free, and nobody uses it afterwards.
    unsafe {
        let copy = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0.cast()));
        copy
    }
}

#[cfg(test)]
#[path = "../../tests/unit/media/sound.rs"]
mod tests;
