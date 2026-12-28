use super::*;
use crate::test_place::noise;

#[test]
fn numbers_and_bytes_look_like_the_published_examples() {
    // From the page about the encoding: 150 in field 1, and "testing" in field 2.
    assert_eq!(Out::new().number(1, 150).done(), [0x08, 0x96, 0x01]);
    assert_eq!(Out::new().bytes(2, "testing").done(), *b"\x12\x07testing");
    let all = Out::new().number(1, u64::MAX).number(1, 7).bytes(3, "a").bytes(3, "b").number(300, 0).done();
    let read = Message::read(&all).unwrap();
    assert_eq!((read.number(1), read.number(300), read.number(2)), (Some(7), Some(0), None));
    assert_eq!((read.text(3), read.bytes(1)), (Some("b"), None));
    assert!(read.every(3).eq([b"a", b"b"]));
    // Numbers of a fixed size are skipped.
    let fixed = Message::read(&[0x09, 1, 2, 3, 4, 5, 6, 7, 8, 0x15, 1, 2, 3, 4, 0x18, 5]).unwrap();
    assert_eq!(fixed.number(3), Some(5));
}

#[test]
fn broken_messages_are_refused() {
    for bytes in [
        &[0x08][..],
        &[0x08, 0x80],
        &[0x12, 5, 1],
        &[0x0B],
        &[0x09, 1],
        &[0x12, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 1],
        &[0x08, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 1],
        &[8, 1].repeat(4097),
    ] {
        assert!(Message::read(bytes).is_none());
    }
    for seed in 0..5000 {
        let _ = Message::read(&noise(seed, 40)).and_then(|message| message.message(1).map(drop));
    }
}
