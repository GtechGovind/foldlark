use super::*;

#[test]
fn rows_keep_their_columns() {
    let whole = hex_row(b"MZ\x90\x00 A\xFF~", 8);
    assert_eq!(whole, "4D 5A 90 00  20 41 FF 7E  MZ.. A.~");
    assert_eq!(whole.len(), hex_letters(8));
    let last = hex_row(b"end", 8);
    assert_eq!(last, format!("65 6E 64{}end", " ".repeat(18)));
    assert_eq!(whole.find('M'), last.find('e'));
}

#[test]
fn places_have_room_for_very_large_files() {
    assert_eq!(hex_place(0x1F0, 1000), "000001F0");
    assert_eq!(hex_place(5 << 40, 6 << 40), "050000000000");
}
