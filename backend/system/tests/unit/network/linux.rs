use super::*;

#[test]
fn a_linux_path_is_in_the_folder_windows_shows_for_its_system() {
    assert_eq!(path_in("Debian", "/home/a"), PathBuf::from(r"\\wsl.localhost\Debian\home\a"));
    assert_eq!(path_in("Debian", "/"), PathBuf::from(r"\\wsl.localhost\Debian\"));
}

#[test]
fn only_an_installed_system_has_paths() {
    if linux_systems().is_empty() {
        assert_eq!(linux_path("/home"), None);
    }
}
