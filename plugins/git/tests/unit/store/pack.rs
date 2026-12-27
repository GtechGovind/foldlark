use super::*;

#[test]
fn changes_are_applied() {
    // From "hello world": copy five bytes from the start, then add "!!".
    let change = [11, 7, 0b1001_0000, 5, 2, b'!', b'!'];
    assert_eq!(apply(b"hello world", &change).unwrap(), b"hello!!");
}

#[test]
fn damaged_changes_are_refused() {
    let hello = b"hello world";
    let bad: [&[u8]; 8] = [
        &[],
        &[10, 1, 1, b'x'],
        &[11, 2, 1, b'x'],
        &[11, 1, 0],
        &[11, 1, 5, b'x'],
        &[11, 20, 0b1001_0001, 5, 20],
        &[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 1],
        &[11, 0xFF, 0xFF, 0xFF, 0xFF, 0x7F],
    ];
    for change in bad {
        assert_eq!(apply(hello, change), Err(DAMAGED), "{change:?}");
    }
}
