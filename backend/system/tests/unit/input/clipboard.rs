use super::*;

#[test]
fn nothing_to_copy_keeps_the_clipboard_as_it_is() {
    // This returns before the clipboard is touched. Tests never use the real one.
    assert_eq!(put_on_clipboard(&[], true), Err(ClipboardError::NoFiles));
}

#[test]
fn a_failed_allocation_has_a_code() {
    assert_eq!(ClipboardError::from(Error::empty()).code(), "failed");
}
