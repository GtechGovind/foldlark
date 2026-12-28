use std::path::Path;

use super::*;

// Tests never use the real clipboard.
#[test]
fn only_a_full_path_on_a_drive_is_one() {
    assert_eq!(local_path(" \"C:\\Users\\me\\a file.txt\"\r\n").as_deref(), Some(Path::new(r"C:\Users\me\a file.txt")));
    assert_eq!(local_path("D:").as_deref(), Some(Path::new(r"D:\")));
    for other in ["my secret", "", r"notes\a.txt", "https://example.com/a", "C:\\one\r\nC:\\two"] {
        assert_eq!(local_path(other), None, "{other}");
    }
}

#[test]
fn another_pc_and_devices_are_never_asked() {
    for other in [r"\\server\share", r"\\?\UNC\server\share", r"\\.\PhysicalDrive0", r"\\?\C:\one", "//server/share"] {
        assert_eq!(local_path(other), None, "{other}");
    }
}
