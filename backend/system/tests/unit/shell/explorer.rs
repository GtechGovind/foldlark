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
