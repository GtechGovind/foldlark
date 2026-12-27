use super::*;

const TEXT: &str = "Grüße, 日本語, привет 😀\r\nsecond line\n";

fn utf16(text: &str, encoding: Encoding) -> Vec<u8> {
    text.encode_utf16()
        .flat_map(|unit| if encoding == Encoding::Utf16Be { unit.to_be_bytes() } else { unit.to_le_bytes() })
        .collect()
}

fn read(bytes: &[u8]) -> (Encoding, String) {
    let (encoding, mark) = detect(bytes, true).unwrap();
    (encoding, encoding.decode(&bytes[mark..]))
}

#[test]
fn letters_are_right_in_every_encoding_with_and_without_a_mark() {
    assert_eq!(read(TEXT.as_bytes()), (Encoding::Utf8, TEXT.into()));
    assert_eq!(read(&[&[0xEF, 0xBB, 0xBF], TEXT.as_bytes()].concat()), (Encoding::Utf8, TEXT.into()));
    for (encoding, mark) in [(Encoding::Utf16Le, [0xFF, 0xFE]), (Encoding::Utf16Be, [0xFE, 0xFF])] {
        let bytes = utf16(TEXT, encoding);
        assert_eq!(read(&bytes), (encoding, TEXT.into()));
        assert_eq!(read(&[&mark, bytes.as_slice()].concat()), (encoding, TEXT.into()));
    }
    assert_eq!(read(b"caf\xE9 \x80 5 \x93ok\x94"), (Encoding::Windows1252, "café € 5 “ok”".into()));
    assert_eq!(read(b"caf\xE9"), (Encoding::Windows1252, "café".into()));
    assert_eq!(read(b""), (Encoding::Utf8, String::new()));
}

#[test]
fn a_letter_cut_at_the_end_of_the_first_part_is_still_utf8() {
    let cut = &"é".as_bytes()[..1];
    assert_eq!(detect(cut, false), Some((Encoding::Utf8, 0)));
    assert_eq!(detect(cut, true), Some((Encoding::Windows1252, 0)));
}

#[test]
fn other_data_is_not_text() {
    let png = b"\x89PNG\r\n\x1A\n\0\0\0\rIHDR\0\0\x01\0";
    let program = b"MZ\x90\0\x03\0\0\0\x04\0\0\0\xFF\xFF\0\0";
    // Every byte value except zero, as packed data has.
    let packed: Vec<u8> = (1..=255).collect();
    for bytes in [png.as_slice(), program, &packed, &[0; 64], &[0xFF, 0xFE, 0, 0, 1, 0]] {
        assert_eq!(detect(bytes, true), None);
    }
}

#[test]
fn a_few_wrong_bytes_do_not_change_the_encoding() {
    // One Windows-1252 byte in a UTF-8 file.
    assert_eq!(read(b"\xE6\x97\xA5\xE6\x9C\xAC \xFC"), (Encoding::Utf8, "日本 ü".into()));
    // Programs that crash leave zero bytes in their logs. That does not make them UTF-16.
    let log = "a line of a log\n".repeat(20) + "\0\0\0" + &"é\n".repeat(20);
    assert_eq!(read(log.as_bytes()), (Encoding::Utf8, log));
    assert_eq!(detect(b"abc\0def", true), None);
    // Icon letters are normal in UTF-16 text that has a mark.
    assert_eq!(read(&[0xFF, 0xFE, 0x01, 0xE0]), (Encoding::Utf16Le, "\u{E001}".into()));
}

#[test]
fn a_wrong_byte_in_utf8_spoils_only_itself() {
    assert_eq!(Encoding::Utf8.decode("日本 \u{1F600}".as_bytes()), "日本 😀");
    assert_eq!(Encoding::Utf8.decode(b"\xE6\x97\xA5 \xFC ok"), "日 ü ok");
    assert_eq!(Encoding::Utf16Le.decode(&[0x00, 0xD8, b'a', 0, 7]), "\u{FFFD}a");
}
