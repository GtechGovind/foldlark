//! The real clipboard belongs to the user, so only what happens to its content is tested.

use super::*;

#[test]
fn a_text_ends_at_its_mark() {
    let units: Vec<u8> = "grün 📁\0rest".encode_utf16().flat_map(u16::to_le_bytes).collect();
    assert_eq!(utf8(&units), "grün 📁".as_bytes());
    assert_eq!(utf8(&[]), b"");
}

#[test]
fn what_is_behind_a_png_is_left_out() {
    let file = b"\x89PNG....IEND\xae\x42\x60\x82".to_vec();
    assert_eq!(whole_png([file.clone(), vec![0; 5]].concat()), file);
    assert_eq!(whole_png(b"no end".to_vec()), b"no end");
}
