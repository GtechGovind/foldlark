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
mod tests {
    use super::*;

    #[test]
    fn turning_moves_every_pixel_to_the_right_place() {
        // 1 2 3
        // 4 5 6
        let pixels = (1..=6).flat_map(|number| [number; 4]).collect();
        let image = to_image(Picture { width: 3, height: 2, pixels }).unwrap();
        for (turns, width, expected) in
            [(1, 2, [4, 1, 5, 2, 6, 3]), (2, 3, [6, 5, 4, 3, 2, 1]), (3, 2, [3, 6, 2, 5, 1, 4])]
        {
            let turned = turned(&image, turns).unwrap();
            assert_eq!(i32::from(turned.size(0).width), width);
            let seen: Vec<u8> = turned.as_bytes(0).unwrap().iter().step_by(4).copied().collect();
            assert_eq!(seen, expected);
        }
    }
}
