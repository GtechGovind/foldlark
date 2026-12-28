use super::*;

#[test]
fn the_check_number_is_the_known_one() {
    let mut crc = Crc::new();
    crc.add(b"123456789");
    assert_eq!(crc.value(), 0xCBF4_3926);
    let mut parts = Crc::new();
    [&b"1234"[..], b"5", b"6789"].into_iter().for_each(|part| parts.add(part));
    assert_eq!(parts.value(), 0xCBF4_3926);
}
