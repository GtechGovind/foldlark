//! Makes the pictures that GPUI draws, and turns them.

use std::sync::Arc;

use backend_engine::media::Picture;
use gpui::{App, DevicePixels, RenderImage, SvgSize, Task, prelude::*, size};
use image::{Frame, RgbaImage};

/// Draws an SVG, away from the window's thread. `None` when it is broken.
pub fn draw(svg: Arc<[u8]>, edge: u32, cx: &App) -> Task<Option<Arc<RenderImage>>> {
    let renderer = cx.svg_renderer();
    let width = SvgSize::Size(size(DevicePixels(edge as i32), DevicePixels(edge as i32)));
    cx.background_spawn(async move { renderer.render_parsed(&renderer.parse_svg(&svg).ok()?, width).ok() })
}

/// Draws an SVG picture in the size that it names itself, but never wider than `most`.
pub fn draw_usual(svg: Arc<[u8]>, most: u32, cx: &App) -> Task<Option<Arc<RenderImage>>> {
    let renderer = cx.svg_renderer();
    cx.background_spawn(async move {
        let svg = renderer.parse_svg(&svg).ok()?;
        let usual = renderer.render_parsed(&svg, SvgSize::ScaleFactor(1.)).ok()?;
        if i32::from(usual.size(0).width) <= most as i32 {
            return Some(usual);
        }
        let most = DevicePixels(most as i32);
        renderer.render_parsed(&svg, SvgSize::Size(size(most, most))).ok()
    })
}

pub fn to_image(picture: Picture) -> Option<Arc<RenderImage>> {
    // `None` only when there are fewer pixels than the size says, which the engine never sends.
    let pixels = RgbaImage::from_raw(picture.width, picture.height, picture.pixels)?;
    Some(Arc::new(RenderImage::new(vec![Frame::new(pixels)])))
}

/// The same picture after 1 to 3 quarter turns to the right.
pub fn turned(image: &RenderImage, turns: u8) -> Option<Arc<RenderImage>> {
    let pixels = image.as_bytes(0)?.as_chunks::<4>().0;
    let (width, height) = (i32::from(image.size(0).width) as usize, i32::from(image.size(0).height) as usize);
    let (new_width, new_height) = if turns == 2 { (width, height) } else { (height, width) };
    let mut turned = Vec::with_capacity(pixels.len() * 4);
    for y in 0..new_height {
        for x in 0..new_width {
            let (from_x, from_y) = match turns {
                1 => (y, height - 1 - x),
                2 => (width - 1 - x, height - 1 - y),
                _ => (width - 1 - y, x),
            };
            turned.extend_from_slice(&pixels[from_y * width + from_x]);
        }
    }
    to_image(Picture { width: new_width as u32, height: new_height as u32, pixels: turned })
}

#[cfg(test)]
#[path = "../../tests/unit/preview/pixels.rs"]
mod tests;
