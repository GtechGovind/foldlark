use miniz_oxide::deflate::compress_to_vec_zlib;

use super::{super::object::Object, *};

fn number(name: &str, value: f64) -> (String, Object) {
    (name.into(), Object::Number(value))
}

fn open(bytes: &[u8], name: &str) -> Vec<u8> {
    unpack(bytes.to_vec(), name, None).unwrap()
}

#[test]
fn text_forms_become_bytes() {
    assert_eq!(open(b"48 65 6C6c6F>", "ASCIIHexDecode"), b"Hello");
    // An odd digit at the end counts as if a zero followed.
    assert_eq!(open(b"7>", "AHx"), b"p");
    assert_eq!(open(b"87cURD]i,\"Ebo80~>", "ASCII85Decode"), b"Hello World!");
    assert_eq!(open(b"z~>", "A85"), [0; 4]);
}

#[test]
fn repeated_bytes_are_written_out() {
    assert_eq!(open(&[2, b'a', b'b', b'c', 254, b'x', 128, 9], "RunLengthDecode"), b"abcxxx");
}

#[test]
fn lzw_as_in_the_standard() {
    let packed = [0x80, 0x0B, 0x60, 0x50, 0x22, 0x0C, 0x0C, 0x85, 0x01];
    assert_eq!(open(&packed, "LZWDecode"), [45, 45, 45, 45, 45, 65, 45, 45, 45, 66]);
}

#[test]
fn deflate_also_when_it_is_cut() {
    let text = b"some words that come again, some words that come again".repeat(50);
    let packed = compress_to_vec_zlib(&text, 6);
    assert_eq!(open(&packed, "FlateDecode"), text);
    let part = open(&packed[..packed.len() - 8], "Fl");
    assert!(!part.is_empty() && text.starts_with(&part));
}

#[test]
fn rows_that_say_only_the_difference() {
    let facts = [number("Predictor", 12.), number("Columns", 3.)].into_iter().collect();
    // The first row is as it is, the second one says what is added to the one above, the third to the left.
    let rows = [0, 1, 2, 3, 2, 1, 1, 1, 1, 5, 1, 1];
    let open = unpack(compress_to_vec_zlib(&rows, 6), "FlateDecode", Some(&facts)).unwrap();
    assert_eq!(open, [1, 2, 3, 2, 3, 4, 5, 6, 7]);
}

#[test]
fn rubbish_never_panics() {
    for name in ["FlateDecode", "LZWDecode", "ASCII85Decode", "ASCIIHexDecode", "RunLengthDecode"] {
        for seed in 1..200 {
            for predictor in [1., 2., 15.] {
                let facts = [number("Predictor", predictor), number("Columns", -5.), number("Colors", 1e9)];
                unpack(crate::samples::random(seed, 300), name, Some(&facts.into_iter().collect()));
            }
        }
    }
    assert!(unpack(vec![1], "DCTDecode", None).is_none());
}
