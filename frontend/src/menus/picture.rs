//! Icons of other programs. Many are only black or only white, and would not be seen on a menu of the same colour.

use std::sync::Arc;

use backend_engine::media::Picture;
use gpui::{RenderImage, Rgba};

use crate::preview::to_image;

/// Less than this is not seen, and its colour may be anything.
const SEEN: u8 = 24;
/// Red, green and blue of a grey are not further apart.
const GREY: u8 = 24;
/// Up to here a grey is dark, and from the other on it is light.
const DARK: u8 = 80;
const LIGHT: u8 = 190;

/// The icon as it is drawn. One with only dark or only light grey gets the colour of the text beside it.
pub fn picture(image: impl Into<Picture>, text: Rgba) -> Option<Arc<RenderImage>> {
    let mut image = image.into();
    if has_one_tone(&image.pixels) {
        let [red, green, blue] = [text.r, text.g, text.b].map(|part| (part * 255.).round() as u8);
        for pixel in image.pixels.as_chunks_mut::<4>().0 {
            pixel[..3].copy_from_slice(&[blue, green, red]);
        }
    }
    to_image(image)
}

fn has_one_tone(rgba: &[u8]) -> bool {
    let (mut darkest, mut lightest) = (u8::MAX, 0);
    for [blue, green, red, alpha] in rgba.as_chunks::<4>().0 {
        if *alpha < SEEN {
            continue;
        }
        let (least, most) = (*red.min(green).min(blue), *red.max(green).max(blue));
        if most - least > GREY {
            return false;
        }
        (darkest, lightest) = (darkest.min(least), lightest.max(most));
    }
    lightest <= DARK || darkest >= LIGHT
}

#[cfg(test)]
#[path = "../../tests/unit/menus/picture.rs"]
mod tests;
