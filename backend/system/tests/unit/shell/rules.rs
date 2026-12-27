use super::*;

#[test]
fn each_letter_has_its_own_bit() {
    let drives = Drives(0b1000);
    for on in [r"D:\", "d:/a/b.txt", r"\\?\D:\a"] {
        assert!(drives.have(Path::new(on)), "{on}");
    }
    for other in [r"C:\", r"\\server\d", "d", ""] {
        assert!(!drives.have(Path::new(other)), "{other}");
    }
    assert!(Drives(1 << 25).have(Path::new(r"Z:\")));
    assert!(!Drives::default().have(Path::new(r"A:\")));
}

#[test]
fn a_rule_that_nobody_made_is_off() {
    assert!(!is_set("NoSuchRule7f3a"));
}
