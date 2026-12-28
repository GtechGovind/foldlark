use super::*;

#[test]
fn a_share_names_its_computer() {
    assert_eq!(computer(r"\\nas\photos"), Some("nas"));
    assert_eq!(computer(r"\\nas"), Some("nas"));
    for text in [r"C:\a", r"\\", ""] {
        assert_eq!(computer(text), None);
    }
}

#[test]
fn hidden_shares_of_this_pc_are_left_out() {
    // Whether this PC answers depends on its settings. What it says must be clean.
    assert!(shares_of("localhost").iter().all(|name| !name.ends_with('$')));
}
