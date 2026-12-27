use super::*;

fn admin(folder: &str, has_terminal: bool) -> (String, String) {
    let terminal = has_terminal.then(|| PathBuf::from("wt.exe"));
    let (program, arguments) = for_admin(Path::new(folder), terminal).unwrap();
    (program.file_name().unwrap().to_string_lossy().into(), arguments.into_string().unwrap())
}

#[test]
fn a_folder_name_can_never_become_a_command() {
    assert_eq!(admin(r"D:\My files", true), ("wt.exe".into(), r#"-d "D:\My files""#.into()));
    // The backslash would otherwise belong to the quote.
    assert_eq!(admin(r"C:\", true).1, r#"-d "C:\.""#);
    // Windows Terminal would run what is behind the semicolon.
    let (program, arguments) = admin(r"D:\a; calc", true);
    assert_eq!(program, "powershell.exe");
    assert_eq!(arguments, r#"-NoExit -Command "Set-Location -LiteralPath 'D:\a; calc'""#);
    let (_, arguments) = admin(r"D:\it's; $(calc) ’x", false);
    assert_eq!(arguments, r#"-NoExit -Command "Set-Location -LiteralPath 'D:\it''s; $(calc) ’’x'""#);
}

#[test]
fn a_missing_folder_or_a_file_opens_nothing() {
    let missing = env::temp_dir().join("no-such-folder-7f3a");
    assert_eq!(open_terminal(&missing, false), Err(ShellError::NotFound));
    assert_eq!(open_terminal(&missing, true), Err(ShellError::NotFound));
    assert_eq!(open_terminal(&env::current_exe().unwrap(), false), Err(ShellError::NotFound));
}

#[test]
fn a_local_drive_keeps_its_letter() {
    let folder = env::temp_dir();
    assert_eq!(with_share(folder.clone()), folder);
}

#[test]
fn a_named_terminal_needs_a_folder_too() {
    let missing = env::temp_dir().join("no-such-folder-7f3a");
    for terminal in [Terminal::CommandPrompt, Terminal::PowerShell, Terminal::WindowsTerminal] {
        assert_eq!(open_named_terminal(&missing, terminal), Err(ShellError::NotFound));
    }
}
