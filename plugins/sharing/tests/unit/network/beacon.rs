use super::*;

/// Does not start it: that would call the phones of everybody near by.
#[test]
fn the_call_has_the_form_that_phones_know() {
    let content = content([9; 10]);
    assert_eq!(content[..7], [0x2C, 0xFE, 0xFC, 0x12, 0x8E, 0x01, 0x42]);
    assert_eq!((&content[7..15], &content[15..25], content[25]), (&[0; 8][..], &[9; 10][..], 0));
    // With its length and kind it has to fit into the 31 bytes of one call.
    assert!(content.len() + 2 <= 31);
}
