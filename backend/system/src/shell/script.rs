//! Runs a PowerShell script of the user on some files.
//!
//! The paths are arguments of their own. PowerShell reads none of them as a command, whatever a file is called.

use std::{
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::HANDLE,
        System::{
            JobObjects::{AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject},
            Threading::CREATE_NO_WINDOW,
        },
    },
    core::PCWSTR,
};

use super::system_folder;
use crate::operations::shell_path;

const POWERSHELL: &str = r"WindowsPowerShell\v1.0\powershell.exe";
/// Windows takes 32767 letters for a whole command. The rest is for the script itself.
const LONGEST: usize = 32_000;
const LOOK: Duration = Duration::from_millis(100);

/// Runs `script` without a window and waits for its end. An error is a short fixed reason.
///
/// After `limit`, or when `is_stopped` says so, it ends together with every program it started. When it ends by
/// itself, those stay open.
pub fn run_script(
    script: &Path,
    items: &[PathBuf],
    limit: Duration,
    is_stopped: &dyn Fn() -> bool,
) -> Result<(), &'static str> {
    let mut child = command(script, items)?.spawn().map_err(|_| "script_not_started")?;
    let job = match job_for(&child) {
        Ok(job) => job,
        Err(_) => {
            // Without it nothing could stop the programs that the script starts.
            let _ = child.kill();
            return Err("script_not_started");
        }
    };
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(end)) => return if end.success() { Ok(()) } else { Err("script_failed") },
            Ok(None) => {}
            Err(_) => return Err("script_failed"),
        }
        let is_too_long = started.elapsed() >= limit;
        if is_too_long || is_stopped() {
            // SAFETY: the job is ours and open.
            let _ = unsafe { TerminateJobObject(HANDLE(job.as_raw_handle()), 1) };
            let _ = child.wait();
            return Err(if is_too_long { "script_too_long" } else { "cancelled" });
        }
        thread::sleep(LOOK);
    }
}

fn command(script: &Path, items: &[PathBuf]) -> Result<Command, &'static str> {
    let items = items.iter().map(|item| shell_path(item)).collect::<Result<Vec<_>, _>>().map_err(|_| "not_found")?;
    // Two quotes and a space for each.
    let length: usize = items.iter().map(|item| item.as_os_str().len() + 3).sum();
    if length + script.as_os_str().len() > LONGEST {
        return Err("script_too_many");
    }
    let mut command = Command::new(system_folder().join(POWERSHELL));
    // Scripts from the internet still need a signature. Without this no script would run on most PCs.
    command.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned", "-File"]);
    command.arg(script).args(&items);
    if let Some(folder) = items.first().and_then(|item| item.parent()).filter(|folder| folder.is_dir()) {
        command.current_dir(folder);
    }
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0);
    Ok(command)
}

/// Holds the script and all programs it starts, without ending them when it is closed.
fn job_for(child: &Child) -> windows::core::Result<OwnedHandle> {
    // SAFETY: the new handle has no other owner, and the child's handle is open as long as `child`.
    unsafe {
        let job = OwnedHandle::from_raw_handle(CreateJobObjectW(None, PCWSTR::null())?.0);
        AssignProcessToJobObject(HANDLE(job.as_raw_handle()), HANDLE(child.as_raw_handle()))?;
        Ok(job)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/shell/script.rs"]
mod tests;
