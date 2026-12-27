use super::*;

#[test]
fn folders_open_and_files_are_only_selected() {
    let program = env::current_exe().unwrap();
    let folder = program.parent().unwrap();
    assert_eq!(argument(folder.as_os_str()).unwrap(), *format!("\"{}\"", folder.display()));
    assert_eq!(argument(program.as_os_str()).unwrap(), *format!("/select,\"{}\"", program.display()));
    let other_form = format!(r"\\?\{}", program.display());
    assert_eq!(argument(OsStr::new(&other_form)).unwrap(), *format!("/select,\"{}\"", program.display()));
    assert_eq!(argument(OsStr::new("shell:Downloads")).unwrap(), *"\"shell:Downloads\"");
}

#[test]
fn wrong_places_are_refused() {
    for place in [r"C:\no-such-folder-7f3a", "a\" /root,\"b", "shell:x\" /e", ""] {
        assert_eq!(argument(OsStr::new(place)), Err(ShellError::NotFound));
    }
}

#[test]
fn only_places_without_a_real_folder_are_special() {
    let special = [
        "shell:Downloads",
        "Shell:ControlPanelFolder",
        "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}",
        "search-ms:query=a",
        r"\\server",
        r"\\server\",
    ];
    for place in special {
        assert!(is_special(OsStr::new(place)), "{place}");
    }
    for place in [r"C:\", r"C:\shell:", r"\\server\share", r"\\?\C:\a", "", "she", "ü"] {
        assert!(!is_special(OsStr::new(place)), "{place}");
    }
}

#[test]
fn a_place_that_comes_back_is_not_passed_on_again() {
    let place = OsString::from(format!("shell:test-{}", std::process::id()));
    let mark = Mark::set(&place).unwrap();
    // Refused before File Explorer is started.
    assert_eq!(pass_on(&place), Err(ShellError::Failed));
    assert!(Mark::set(OsStr::new("shell:another-test")).is_ok());
    drop(mark);
    assert!(Mark::set(&place).is_ok());
}
