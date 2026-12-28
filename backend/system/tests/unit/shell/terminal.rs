use super::*;

fn admin(folder: &str, has_terminal: bool) -> (String, String) {
    let terminal = has_terminal.then(|| PathBuf::from("wt.exe"));
    let (program, arguments) = for_admin(Path::new(folder), terminal, Terminal::Automatic).unwrap();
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
    for which in [Terminal::Automatic, Terminal::PowerShell, Terminal::CommandPrompt, Terminal::Linux] {
        assert_eq!(open_terminal(&missing, false, which), Err(ShellError::NotFound));
    }
    assert_eq!(open_terminal(&missing, true, Terminal::Automatic), Err(ShellError::NotFound));
    assert_eq!(open_terminal(&env::current_exe().unwrap(), false, Terminal::Automatic), Err(ShellError::NotFound));
}

#[test]
fn a_local_drive_keeps_its_letter() {
    let folder = env::temp_dir();
    assert_eq!(with_share(folder.clone()), folder);
}

#[test]
fn every_choice_keeps_the_folder_name_out_of_the_commands() {
    let folder = Path::new(r"D:\it's & calc");
    let arguments = |which| {
        let (program, arguments) = for_admin(folder, None, which).unwrap();
        assert!(program.ends_with("powershell.exe"));
        arguments.into_string().unwrap()
    };
    assert_eq!(
        arguments(Terminal::CommandPrompt),
        r#"-Command "$env:FOLDLARK_FOLDER = 'D:\it''s & calc'; & (Join-Path $env:SystemRoot 'System32\cmd.exe') /k 'pushd \"%FOLDLARK_FOLDER%\"'""#
    );
    assert_eq!(
        arguments(Terminal::Linux),
        r#"-Command "Set-Location -LiteralPath 'D:\it''s & calc'; & (Join-Path $env:SystemRoot 'System32\wsl.exe')""#
    );
}

/// Runs a hidden prompt with the real command, and lets it say where it is.
#[test]
fn a_folder_named_like_a_command_is_only_a_folder() {
    let place = env::temp_dir().join(format!("terminal-{}", std::process::id()));
    let folder = place.join("x & echo ran & %OS% ^ (1)");
    std::fs::create_dir_all(&folder).unwrap();
    let said = Command::new(in_windows(PROMPT).unwrap())
        .env(FOLDER, &folder)
        .raw_arg(format!("/d /c {GO_THERE} && cd"))
        .creation_flags(windows::Win32::System::Threading::CREATE_NO_WINDOW.0)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&place).unwrap();
    assert_eq!(String::from_utf8_lossy(&said.stdout).trim(), folder.to_str().unwrap());
}

#[test]
fn network_folders_get_a_letter_in_the_prompt() {
    let arguments = |folder: &str| {
        let command = command_prompt(Path::new(folder)).unwrap();
        (command.get_args().count(), command.get_envs().count())
    };
    assert_eq!(arguments(r"C:\a"), (0, 0));
    assert_eq!(arguments(r"\\server\share\a"), (1, 1));
}

#[test]
fn a_folder_in_linux_opens_linux() {
    assert_eq!(joined(&for_linux("Ubuntu", "/home/a b")), r#""--distribution" "Ubuntu" "--cd" "/home/a b""#);
    assert_eq!(joined(&[r#"a" --exec "x"#, r"b\", r#"c\"d"#]), r#""a\" --exec \"x" "b\\" "c\\\"d""#);
}

#[test]
fn windows_terminal_comes_first_when_it_is_installed() {
    let sign = PathBuf::from(env::var_os("LOCALAPPDATA").unwrap()).join(r"Microsoft\WindowsApps\wt.exe");
    assert_eq!(windows_terminal(), sign.symlink_metadata().is_ok().then_some(sign));
    // Another choice of the user, or a PC without it, starts PowerShell of Windows by its full path.
    let (program, _) = for_admin(Path::new(r"D:\a"), None, Terminal::PowerShell).unwrap();
    assert!(program.is_absolute() && program.is_file(), "{program:?}");
}
