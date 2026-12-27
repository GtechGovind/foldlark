use super::*;

#[test]
fn paths_get_the_form_the_shell_understands() {
    let plain = |path: &str| shell_path(Path::new(path)).ok().map(PathBuf::into_os_string);
    assert_eq!(plain(r"\\?\C:\a\b.txt").unwrap(), r"C:\a\b.txt");
    assert_eq!(plain(r"\\?\UNC\server\share\a").unwrap(), r"\\server\share\a");
    assert_eq!(plain("C:/a/b").unwrap(), r"C:\a\b");
    assert_eq!(plain(r"\\server\share\a").unwrap(), r"\\server\share\a");
}

#[test]
fn a_name_the_shell_would_change_is_refused() {
    assert!(shell_path(Path::new(r"\\?\C:\a\odd.")).is_err());
    assert!(shell_path(Path::new(r"\\?\C:\odd \a")).is_err());
    assert!(check_name(OsStr::new(".gitignore")).is_ok());
}
