use super::*;

/// The window itself is never opened here, because it shares real folders.
#[test]
fn the_window_is_there_and_only_folders_get_it() {
    assert!(has_window());
    assert_eq!(share_folder(Path::new(r"Q:\not there")), Err(ShellError::NotFound));
}
