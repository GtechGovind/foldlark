//! Opens a terminal in a folder, as the user or as administrator.
//!
//! Windows Terminal comes first, and Windows PowerShell when it is not installed. A folder's name is
//! never part of a command that could run something. A folder of a Linux system opens in Linux itself.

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
use crate::{
    drives::{linux_path, wsl},
    operations::{on_com_thread, shell_path},
};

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
    let terminal = windows_terminal();
    if let Some((system, inside)) = linux_path(folder) {
        if as_admin {
            return on_com_thread(|| run_as_admin(&wsl(), &quoted(&for_linux(&system, &inside))))?;
        }
        return open_linux(&for_linux(&system, &inside), terminal);
    }
    let folder = shell_path(folder)?;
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

fn for_linux<'a>(system: &'a str, inside: &'a str) -> [&'a str; 4] {
    ["--distribution", system, "--cd", inside]
}

fn open_linux(arguments: &[&str], terminal: Option<PathBuf>) -> Result<(), ShellError> {
    // For Windows Terminal a semicolon starts another command.
    if let Some(terminal) = terminal
        && !arguments.iter().any(|argument| argument.contains(';'))
        && Command::new(terminal).arg(wsl()).args(arguments).spawn().is_ok()
    {
        return Ok(());
    }
    Command::new(wsl()).args(arguments).creation_flags(CREATE_NEW_CONSOLE.0).spawn()?;
    Ok(())
}

/// One text that programs take apart again as Windows' own rule says.
fn quoted(arguments: &[&str]) -> OsString {
    let mut all = String::new();
    for argument in arguments {
        all.push_str(if all.is_empty() { "\"" } else { " \"" });
        let mut slashes = 0;
        for letter in argument.chars() {
            match letter {
                '\\' => slashes += 1,
                // Before a quote each backslash counts half.
                '"' => all.extend(std::iter::repeat_n('\\', slashes + 1)),
                _ => slashes = 0,
            }
            if letter == '"' {
                slashes = 0;
            }
            all.push(letter);
        }
        all.extend(std::iter::repeat_n('\\', slashes));
        all.push('"');
    }
    all.into()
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
#[path = "../../tests/unit/shell/terminal.rs"]
mod tests;
