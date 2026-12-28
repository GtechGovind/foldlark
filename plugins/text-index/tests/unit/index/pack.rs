use super::*;

#[test]
fn text_comes_back_and_is_smaller() {
    let text = "Ein größerer Text über Haushalte. ".repeat(200);
    let packed = pack(&text).unwrap();
    assert!(packed.len() < text.len() / 2);
    assert_eq!(unpack(&packed).as_ref(), Some(&text));
    assert_eq!(unpack(&pack("x").unwrap()).as_deref(), Some("x"));
}

#[test]
fn damage_is_noticed() {
    let mut packed = pack(&"text ".repeat(1000)).unwrap();
    let half = packed.len() / 2;
    assert_eq!(unpack(&packed[..half]), None);
    assert_eq!(unpack(b"rubbish"), None);
    // The size it claims.
    packed[8..24].fill(0xFF);
    assert_eq!(unpack(&packed), None);
}
