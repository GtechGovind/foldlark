use super::*;

#[test]
fn windows_errors_become_the_right_reason() {
    for (number, code) in [
        (5, "access_denied"),
        (3, "not_found"),
        (21, "drive_gone"),
        (433, "drive_gone"),
        (1167, "drive_gone"),
        (53, "network"),
        (64, "network"),
        (87, "other"),
        (0x8031_0000_u32.cast_signed(), "locked"),
    ] {
        assert_eq!(FolderError::from(io::Error::from_raw_os_error(number)).code(), code, "{number}");
    }
    let locked = windows::core::HRESULT(0x8031_0000_u32.cast_signed());
    assert_eq!(FolderError::from(windows::core::Error::from(locked)), FolderError::Locked);
}
