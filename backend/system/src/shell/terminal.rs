//! Opens a terminal in a folder, as the user or as administrator.
//!
//! Windows Terminal comes first, and Windows PowerShell when it is not installed. A folder's name is
//! never part of a command that could run something.

use std::{
    env,
    ffi::OsString,
    os::windows::process::CommandExt,
    path::{Component, Path, PathBuf, Prefix},
    process::Command,
};

use backend_core::logs::{Job, events};
use windows::{
    Win32::{
        System::{
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW},
            Threading::CREATE_NEW_CONSOLE,
        },
        UI::{
            Shell::{SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW},
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
    core::{HSTRING, PCWSTR, w},
};

use super::ShellError;
use crate::operations::{on_com_thread, shell_path};

/// Opens a terminal in `folder`. As administrator, Windows first asks the user.
pub fn open_terminal(folder: &Path, as_admin: bool) -> Result<(), ShellError> {
    let job = Job::start(events::TERMINAL_OPEN);
    let result = open(folder, as_admin);
    match result {
        Ok(()) => job.done(None),
        // The user said no to Windows' question.
        Err(ShellError::Cancelled) => drop(job),
        Err(reason) => job.failed(reason.code()),
    }
    result
}

fn open(folder: &Path, as_admin: bool) -> Result<(), ShellError> {
    if !folder.metadata()?.is_dir() {
        return Err(ShellError::NotFound);
    }
    let folder = shell_path(folder)?;
    let terminal = windows_terminal();
    if as_admin {
        let (program, arguments) = for_admin(&with_share(folder), terminal)?;
        return on_com_thread(|| run_as_admin(&program, &arguments))?;
    }
    // Both start in the folder itself, so its name is not in the command at all.
    if let Some(terminal) = terminal
        && Command::new(terminal).args(["-d", "."]).current_dir(&folder).spawn().is_ok()
    {
        return Ok(());
    }
    Command::new(powershell()?).current_dir(&folder).creation_flags(CREATE_NEW_CONSOLE.0).spawn()?;
    Ok(())
}

/// The program and its arguments. An elevated program may ignore where it was started, so the folder is named.
fn for_admin(folder: &Path, terminal: Option<PathBuf>) -> Result<(PathBuf, OsString), ShellError> {
    let name = folder.to_str().ok_or(ShellError::Failed)?;
    match terminal {
        // For Windows Terminal a semicolon starts another command.
        Some(terminal) if !name.contains(';') => {
            // A backslash at the end, as in C:\, would swallow the closing quote.
            let end = if name.ends_with('\\') { "." } else { "" };
            Ok((terminal, format!("-d \"{name}{end}\"").into()))
        }
        _ => {
            // PowerShell ends a quoted text at any of these signs. Two of them mean the sign itself.
            let mut quoted = String::with_capacity(name.len());
            for sign in name.chars() {
                if matches!(sign, '\'' | '‘' | '’' | '‚' | '‛') {
                    quoted.push(sign);
                }
                quoted.push(sign);
            }
            let end = if name.ends_with('\\') { "." } else { "" };
            let command = format!("-NoExit -Command \"Set-Location -LiteralPath '{quoted}{end}'\"");
            Ok((powershell()?, command.into()))
        }
    }
}

fn run_as_admin(program: &Path, arguments: &OsString) -> Result<(), ShellError> {
    let (program, arguments) = (HSTRING::from(program), HSTRING::from(arguments.as_os_str()));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // This thread ends right after the call, so Windows must finish its work before returning.
        fMask: SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(program.as_ptr()),
        lpParameters: PCWSTR(arguments.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: `info` has its size set, and the texts it points to live through the call.
    Ok(unsafe { ShellExecuteExW(&mut info) }?)
}

/// Where Windows Terminal is, if it is installed.
fn windows_terminal() -> Option<PathBuf> {
    let path = PathBuf::from(env::var_os("LOCALAPPDATA")?).join(r"Microsoft\WindowsApps\wt.exe");
    // It is only a sign to the real program, so it must not be followed.
    path.symlink_metadata().is_ok().then_some(path)
}

/// The full path, so that no other powershell.exe can take its place.
fn powershell() -> Result<PathBuf, ShellError> {
    let windows = PathBuf::from(env::var_os("SystemRoot").ok_or(ShellError::Failed)?);
    Ok(windows.join(r"System32\WindowsPowerShell\v1.0\powershell.exe"))
}

/// A network drive's letter is often missing for an administrator, but its share is not.
fn with_share(folder: PathBuf) -> PathBuf {
    let Some(Component::Prefix(prefix)) = folder.components().next() else { return folder };
    let Prefix::Disk(letter) = prefix.kind() else { return folder };
    let Some(share) = share_of(char::from(letter)) else { return folder };
    // The first part is the letter and the second is the backslash behind it.
    share.join(folder.components().skip(2).collect::<PathBuf>())
}

/// What Windows remembers for a network drive.
fn share_of(letter: char) -> Option<PathBuf> {
    let mut text = [0_u16; 1024];
    let mut size = u32::try_from(size_of_val(&text)).ok()?;
    let key = HSTRING::from(format!(r"Network\{letter}"));
    // SAFETY: Windows writes at most `size` bytes to `text`, and both outlive the call.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &key,
            w!("RemotePath"),
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let share = String::from_utf16(text.split(|unit| *unit == 0).next()?).ok()?;
    (read.is_ok() && !share.is_empty()).then(|| share.into())
}

#[cfg(test)]
mod tests {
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
}
