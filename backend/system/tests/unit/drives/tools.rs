use super::*;

#[test]
fn the_drive_of_windows_is_never_formatted() {
    let own = PathBuf::from(format!(r"{}\", env::var("SystemDrive").unwrap()));
    assert!(!can_format(&own));
    // Asking for it all the same opens no window.
    assert_eq!(open_tool(&own, DriveTool::Format), Err(ShellError::AccessDenied));
    let other = if letter(&own) == Some(b'Q') { r"R:\" } else { r"Q:\" };
    assert!(can_format(Path::new(other)));
    assert!(!can_format(Path::new(r"\\server\share")));
}

#[test]
fn the_tools_are_part_of_this_windows() {
    for name in ["cleanmgr.exe", "dfrgui.exe"] {
        assert!(program(name).is_file(), "{name}");
    }
}
