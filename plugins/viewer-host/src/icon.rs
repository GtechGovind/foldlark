//! Icons: every size that is in the file.

use plugin_api::viewer::Answer;
use windows::Win32::{
    Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICBitmapDecoder, IWICImagingFactory,
        WICConvertBitmapSource, WICDecodeMetadataCacheOnDemand,
    },
    System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
};

use crate::{Fail, Picture, stream::Input};

/// Real ones have about ten.
const MOST: u32 = 64;
const LARGEST: u32 = 1024;

pub struct Icon {
    decoder: IWICBitmapDecoder,
    /// Which picture of the file, and its size. The largest is first.
    sizes: Vec<(u32, (u32, u32))>,
}

// SAFETY: Windows' picture objects may be used from any thread. They lie behind a lock.
unsafe impl Send for Icon {}

impl Icon {
    pub fn open(input: &Input) -> Result<Self, Fail> {
        // SAFETY: every object is alive and every pointer is to a local.
        let decoder = unsafe {
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).and_then(
                |imaging: IWICImagingFactory| {
                    let options = WICDecodeMetadataCacheOnDemand;
                    imaging.CreateDecoderFromStream(&input.stream(), std::ptr::null(), options)
                },
            )
        };
        let decoder = decoder.map_err(|_| "damaged")?;
        // SAFETY: as above.
        let count = unsafe { decoder.GetFrameCount() }.map_err(|_| "damaged")?;
        let size = |at| {
            let (mut width, mut height) = (0, 0);
            // SAFETY: as above.
            unsafe { decoder.GetFrame(at).ok()?.GetSize(&mut width, &mut height).ok()? };
            ((1..=LARGEST).contains(&width) && (1..=LARGEST).contains(&height)).then_some((at, (width, height)))
        };
        let mut sizes: Vec<_> = (0..count.min(MOST)).filter_map(size).collect();
        // The same size comes again with fewer colours. The last one has the most.
        sizes.sort_by_key(|(at, size)| std::cmp::Reverse((*size, *at)));
        sizes.dedup_by_key(|(_, size)| *size);
        if sizes.is_empty() { Err("damaged") } else { Ok(Self { decoder, sizes }) }
    }

    pub fn sizes(&self) -> Answer {
        Answer::Sizes(self.sizes.iter().map(|(_, size)| *size).collect())
    }

    pub fn draw(&self, which: u32) -> Result<Picture, Fail> {
        let (at, (width, height)) = *self.sizes.get(which as usize).ok_or("not_found")?;
        let mut pixels = vec![0; width as usize * height as usize * 4];
        // SAFETY: every object is alive, and `pixels` has room for all rows.
        unsafe {
            self.decoder
                .GetFrame(at)
                .and_then(|frame| WICConvertBitmapSource(&GUID_WICPixelFormat32bppBGRA, &frame))
                .and_then(|frame| frame.CopyPixels(std::ptr::null(), width * 4, &mut pixels))
                .map_err(|_| "damaged")?;
        }
        Ok(Picture { width, height, pixels })
    }
}
