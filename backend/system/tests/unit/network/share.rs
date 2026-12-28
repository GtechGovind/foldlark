use super::*;

#[test]
fn paths_to_other_pcs_are_told_apart() {
    for path in [r"\\server", r"\\server\share\a", r"\\?\UNC\server\share"] {
        assert!(is_far(Path::new(path)), "{path}");
    }
    assert!(!is_far(&std::env::temp_dir()));
    assert!(!is_far(Path::new(r"a\b")));
}

/// Only reads what this PC shares itself. That may be nothing.
#[test]
fn the_shares_of_this_pc_are_folders_without_the_hidden_ones() {
    match shares("localhost") {
        Ok(items) => {
            assert!(items.iter().all(|item| item.kind == ItemKind::Folder && !item.name.is_empty()));
            assert!(!items.iter().any(|item| item.name == "IPC$" || item.name == "C$"));
        }
        // Sharing may be turned off, which has to be an answer too.
        Err(error) => assert!(matches!(error, FolderError::Network | FolderError::AccessDenied | FolderError::Other)),
    }
}

#[test]
fn hidden_shares_of_this_pc_are_left_out() {
    // Whether this PC answers depends on its settings. What it says must be clean.
    assert!(shares_of("localhost").iter().all(|name| !name.ends_with('$')));
}
