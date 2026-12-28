use super::*;

#[test]
fn a_path_without_a_connected_letter_stays_as_it_is() {
    // The Windows drive is never a network drive, and the other two have no letter at all.
    for path in [r"C:\Windows\System32", r"\\server\share\a", r"a\b"] {
        assert_eq!(on_network(Path::new(path)), Path::new(path));
    }
}
