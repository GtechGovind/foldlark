use super::*;

#[test]
fn a_share_names_its_computer() {
    assert_eq!(computer(r"\\nas\photos"), Some("nas"));
    assert_eq!(computer(r"\\nas"), Some("nas"));
    for text in [r"C:\a", r"\\", ""] {
        assert_eq!(computer(text), None);
    }
}
