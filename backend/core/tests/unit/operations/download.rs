use super::*;

#[test]
fn only_a_lot_or_the_unknown_asks() {
    let asks = |bytes, is_partial| Download { files: 1, bytes, is_partial }.must_ask();
    assert!(!asks(MUCH - 1, false) && asks(MUCH, false));
    assert!(asks(0, true));
    assert!(!Download::default().must_ask());
}
