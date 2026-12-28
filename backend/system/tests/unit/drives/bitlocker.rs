use super::*;

#[test]
fn each_number_of_windows_has_its_meaning() {
    let all = [0, 1, 2, 3, 4, 5, 6, 7, 8].map(meaning);
    use Protection::{Changing, Locked, Off, On};
    let known = [None, Some(On), Some(Off), Some(Changing), Some(Changing), Some(Changing), Some(Locked), None];
    assert_eq!(all[..8], known);
    assert_eq!(all[8], Some(Changing));
}

/// Only asks, and changes nothing.
#[test]
fn the_drive_of_windows_is_never_locked() {
    let own = PathBuf::from(format!(r"{}\", env::var("SystemDrive").unwrap()));
    assert_ne!(protection(&own), Some(Protection::Locked));
    assert_eq!(lock(&own), Err(ShellError::AccessDenied));
    assert_eq!(protection(Path::new(r"\\?\nothing")), None);
}

#[test]
fn the_programs_are_part_of_this_windows() {
    for name in ["bdeunlock.exe", "manage-bde.exe", "control.exe"] {
        assert!(program(name).is_file(), "{name}");
    }
}
