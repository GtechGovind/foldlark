//! What pages are drawn on: white paper in memory, drawn by the processor and not by the graphics card.
//!
//! The driver of a graphics card is large and has many rights. A bad file should not get near it.

use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use windows::{
    Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct2D::{
                Common::{D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT},
                D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_CPU_READ, D2D1_BITMAP_OPTIONS_TARGET,
                D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_MAP_OPTIONS_READ, D2D1CreateDevice,
                ID2D1DeviceContext,
            },
            Direct3D::D3D_DRIVER_TYPE_WARP,
            Direct3D11::{D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice},
            Dxgi::{Common::DXGI_FORMAT_B8G8R8A8_UNORM, IDXGIDevice},
        },
        System::WinRT::Pdf::{IPdfRendererNative, PdfCreateRenderer},
    },
    core::{Error, Interface, Result},
};

const WHITE: D2D1_COLOR_F = D2D1_COLOR_F { r: 1., g: 1., b: 1., a: 1. };

pub struct Paper {
    context: ID2D1DeviceContext,
    /// Draws the pages of PDF files.
    pub pdf: IPdfRendererNative,
}

// SAFETY: these objects may move between threads as long as only one uses them at a time. The lock around the one
// `Paper` makes sure of that.
unsafe impl Send for Paper {}

impl Paper {
    /// The one sheet that all pages are drawn on, one after the other.
    pub fn take() -> std::result::Result<MutexGuard<'static, Self>, &'static str> {
        static PAPER: OnceLock<Mutex<Paper>> = OnceLock::new();
        if PAPER.get().is_none() {
            // Two threads may both make one. The second is dropped.
            let made = Self::new().map_err(|_| "windows_error")?;
            let _ = PAPER.set(Mutex::new(made));
        }
        let paper = PAPER.get().ok_or("windows_error")?;
        Ok(paper.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn new() -> Result<Self> {
        let mut device = None;
        // SAFETY: the pointer is to a local, and every object is alive.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )?;
            let device: IDXGIDevice = device.ok_or_else(Error::empty)?.cast()?;
            let context = D2D1CreateDevice(&device, None)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            Ok(Self { context, pdf: PdfCreateRenderer(&device)? })
        }
    }

    /// The pixels of what `draw` puts on a white sheet: blue, green, red and alpha.
    pub fn draw(
        &self,
        width: u32,
        height: u32,
        draw: impl FnOnce(&ID2D1DeviceContext) -> Result<()>,
    ) -> Result<Vec<u8>> {
        let size = D2D_SIZE_U { width, height };
        let kind = |options| D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.,
            dpiY: 96.,
            bitmapOptions: options,
            ..Default::default()
        };
        // SAFETY: every object is alive and belongs to the same device. The rows of the open bitmap are read only
        // until it is closed, and each has room for `width` pixels.
        unsafe {
            let sheet = self.context.CreateBitmap(size, None, 0, &kind(D2D1_BITMAP_OPTIONS_TARGET))?;
            self.context.SetTarget(&sheet);
            self.context.BeginDraw();
            self.context.Clear(Some(&WHITE));
            let drawn = draw(&self.context);
            let ended = self.context.EndDraw(None, None);
            self.context.SetTarget(None);
            drawn.and(ended)?;
            let options = D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW;
            let copy = self.context.CreateBitmap(size, None, 0, &kind(options))?;
            copy.CopyFromBitmap(None, &sheet, None)?;
            let open = copy.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
            for row in 0..height as usize {
                let row = open.bits.add(row * open.pitch as usize);
                pixels.extend_from_slice(std::slice::from_raw_parts(row, width as usize * 4));
            }
            copy.Unmap()?;
            Ok(pixels)
        }
    }
}
