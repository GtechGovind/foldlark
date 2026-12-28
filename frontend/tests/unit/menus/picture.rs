use backend_engine::menus::Image;

use super::*;

const TEXT: Rgba = Rgba { r: 1., g: 0.5, b: 0., a: 1. };

/// The first pixel as it is drawn, in blue, green, red and alpha.
fn drawn(pixels: &[[u8; 4]]) -> [u8; 4] {
    let image = Image { width: pixels.len() as u32, height: 1, rgba: pixels.concat() };
    picture(image, TEXT).unwrap().as_bytes(0).unwrap()[..4].try_into().unwrap()
}

#[test]
fn a_black_or_a_white_icon_gets_the_colour_of_the_text() {
    let text = [0, 128, 255, 255];
    assert_eq!(drawn(&[[0, 0, 0, 255], [40, 40, 44, 90]]), text);
    assert_eq!(drawn(&[[255, 255, 255, 255], [230, 230, 230, 255]]), text);
    // What nobody sees does not count.
    assert_eq!(drawn(&[[0, 0, 0, 255], [255, 0, 0, 0]]), text);
}

#[test]
fn other_icons_stay_as_they_are() {
    assert_eq!(drawn(&[[0, 0, 0, 255], [255, 255, 255, 255]]), [0, 0, 0, 255]);
    assert_eq!(drawn(&[[0, 0, 90, 255], [0, 0, 0, 255]]), [90, 0, 0, 255]);
    assert_eq!(drawn(&[[128, 128, 128, 255]]), [128, 128, 128, 255]);
}
