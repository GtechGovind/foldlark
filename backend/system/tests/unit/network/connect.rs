use super::*;
use windows::Win32::Foundation::{ERROR_BAD_NETPATH, ERROR_LOGON_FAILURE};

#[test]
fn reasons_of_windows_are_told_apart() {
    assert_eq!(result(NO_ERROR), Ok(()));
    // Closing the window is no failure.
    assert_eq!(result(WIN32_ERROR(CLOSED)), Err(ConnectError::Cancelled));
    assert_eq!(result(ERROR_OPEN_FILES), Err(ConnectError::InUse));
    assert_eq!(result(ERROR_SESSION_CREDENTIAL_CONFLICT), Err(ConnectError::OtherName));
    assert_eq!(result(ERROR_LOGON_FAILURE), Err(ConnectError::Folder(FolderError::AccessDenied)));
    assert_eq!(result(ERROR_BAD_NETPATH), Err(ConnectError::Folder(FolderError::Network)));
}

#[test]
fn the_share_is_found_in_a_path() {
    assert_eq!(share_of(Path::new(r"\\server\share\a\b")).as_deref(), Some(r"\\server\share"));
    // A drive of this PC stands for no share.
    assert_eq!(share_of(&std::env::temp_dir()), None);
    assert_eq!(share_of(Path::new("a")), None);
}
