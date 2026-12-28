use super::*;

#[test]
fn a_missing_item_starts_no_editor() {
    let missing = std::env::temp_dir().join("no-such-file-51c0.txt");
    assert_eq!(open_in_editor(&[missing], "notepad"), Err(ShellError::NotFound));
}
