use super::*;

#[test]
fn known_reasons_get_their_own_code() {
    let code = |result| OperationError::from_windows(result).code();
    assert_eq!(code(shell::COPYENGINE_E_DISK_FULL), "disk_full");
    assert_eq!(code(shell::COPYENGINE_E_NET_DISCONNECT_DEST), "drive_gone");
    assert_eq!(code(shell::COPYENGINE_E_RECYCLE_SIZE_TOO_BIG), "no_recycle_bin");
    assert_eq!(code(win32::ERROR_SHARING_VIOLATION.to_hresult()), "in_use");
    assert_eq!(code(win32::ERROR_NOT_READY.to_hresult()), "drive_gone");
    assert_eq!(code(HRESULT(0x8000_FFFF_u32.cast_signed())), "failed");
}

#[test]
fn a_rust_file_error_keeps_its_reason() {
    let missing = std::fs::metadata(std::env::temp_dir().join("no-such-file-7f3a")).unwrap_err();
    assert_eq!(OperationError::from(missing), OperationError::NotFound);
}
