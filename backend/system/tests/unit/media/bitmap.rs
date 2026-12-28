use super::*;
use crate::media::load_picture;

/// Two pixels side by side, red and blue.
fn bitmap(bits: u16) -> Vec<u8> {
    let mut all = Vec::new();
    all.extend(40_u32.to_le_bytes());
    all.extend(2_i32.to_le_bytes());
    all.extend(1_i32.to_le_bytes());
    all.extend(1_u16.to_le_bytes());
    all.extend(bits.to_le_bytes());
    all.extend([0; 24]);
    match bits {
        32 => all.extend([0, 0, 255, 0, 255, 0, 0, 0]),
        24 => all.extend([0, 0, 255, 255, 0, 0, 0, 0]),
        _ => {
            // A list of 256 colours, then one byte for each pixel.
            all.extend([0, 0, 255, 0, 255, 0, 0, 0]);
            all.extend([0; 254 * 4]);
            all.extend([0, 1, 0, 0]);
        }
    }
    all
}

#[test]
fn a_copied_picture_becomes_a_png_with_the_same_colours() {
    for bits in [8, 24, 32] {
        let png = png_of_bitmap(&bitmap(bits)).unwrap();
        assert!(png.starts_with(b"\x89PNG"));
        let file = std::env::temp_dir().join(format!("convert-{}-{bits}.png", std::process::id()));
        std::fs::write(&file, &png).unwrap();
        let pixels = load_picture(&file, 10, &|| false).unwrap();
        std::fs::remove_file(&file).unwrap();
        assert_eq!((pixels.width, pixels.height), (2, 1));
        assert_eq!(pixels.rgba, [255, 0, 0, 255, 0, 0, 255, 255], "{bits} bits");
    }
}

#[test]
fn numbers_that_make_no_sense_are_refused() {
    let good = bitmap(24);
    for length in [0, 3, 16, 39] {
        assert!(png_of_bitmap(&good[..length]).is_err());
    }
    let mut many_colors = good.clone();
    many_colors[32..36].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(png_of_bitmap(&many_colors).is_err());
    let mut huge = good;
    huge[4..8].copy_from_slice(&i32::MAX.to_le_bytes());
    assert!(png_of_bitmap(&huge).is_err());
}
