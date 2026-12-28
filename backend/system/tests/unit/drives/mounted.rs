use super::*;

#[test]
fn letters_are_no_folders() {
    let list: Vec<u16> = "D:\\\0C:\\Data\\\0C:\\Für alle\\\0\0".encode_utf16().collect();
    assert_eq!(folders(&list), [PathBuf::from(r"C:\Data\"), PathBuf::from(r"C:\Für alle\")]);
    assert!(folders(&[0, 0]).is_empty() && folders(&[]).is_empty());
}

/// Only asks Windows. Most PCs have none.
#[test]
fn every_folder_that_is_a_drive_can_be_opened() {
    for folder in mounted_folders() {
        assert!(folder.is_absolute() && folder.to_string_lossy().ends_with('\\'));
    }
    // The drive of Windows is found by its letter, so the search itself works.
    let mut name = [0; 64];
    // SAFETY: as above.
    let volumes = Volumes(unsafe { FindFirstVolumeW(&mut name) }.unwrap());
    assert!(text(&name).starts_with(r"\\?\Volume{"));
    drop(volumes);
}
