use super::*;

#[test]
fn known_days_are_right() {
    assert_eq!(date(0), (1970, 1, 1));
    assert_eq!(date(11_016), (2000, 2, 29));
    assert_eq!(date(20_814), (2026, 12, 27));
}
