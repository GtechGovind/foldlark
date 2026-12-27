//! Lets Microsoft Defender, which is part of Windows, look for viruses in files and folders.

use std::{
    env, fs,
    io::Read,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::Duration,
};

use windows::Win32::System::Threading::CREATE_NO_WINDOW;

/// How often a running scan is asked whether it should stop.
const LOOK_EVERY: Duration = Duration::from_millis(50);
/// Its answers are short. The rest is read and forgotten.
const MOST_TEXT: usize = 64 << 10;

/// What a scan of one file or folder ended with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Clean,
    /// Nothing was removed. That is for the user to decide.
    Dangerous,
}

/// Why nothing is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanError {
    /// Defender is not there, or switched off because another antivirus does its work.
    NoAntivirus,
    NotFound,
    Cancelled,
    Failed,
}

impl ScanError {
    /// The fixed text for logs and for looking up what to tell the user.
    pub fn code(self) -> &'static str {
        match self {
            Self::NoAntivirus => "no_antivirus",
            Self::NotFound => "not_found",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
        }
    }
}

/// Scans one file, or a folder with everything inside. It can take minutes.
pub fn scan(path: &Path, stopped: &dyn Fn() -> bool) -> Result<Verdict, ScanError> {
    let program = scanner().ok_or(ScanError::NoAntivirus)?;
    scan_with(&program, path, stopped)
}

fn scan_with(program: &Path, path: &Path, stopped: &dyn Fn() -> bool) -> Result<Verdict, ScanError> {
    path.symlink_metadata().map_err(|_| ScanError::NotFound)?;
    // A path from the root never looks like an option of the program.
    if !path.is_absolute() {
        return Err(ScanError::NotFound);
    }
    let mut child = Command::new(program)
        .args(["-Scan", "-ScanType", "3", "-DisableRemediation", "-File"])
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .map_err(|_| ScanError::NoAntivirus)?;
    // On its own thread, because a program waits when nobody reads what it says.
    let said = child.stdout.take().map(|mut out| {
        thread::spawn(move || {
            let (mut text, mut part) = (Vec::new(), [0; 4096]);
            while let Ok(length @ 1..) = out.read(&mut part) {
                if text.len() < MOST_TEXT {
                    text.extend_from_slice(&part[..length]);
                }
            }
            text
        })
    });
    let code = wait(&mut child, stopped)?;
    let said = said.and_then(|reader| reader.join().ok()).unwrap_or_default();
    verdict(code, &String::from_utf8_lossy(&said))
}

fn wait(child: &mut Child, stopped: &dyn Fn() -> bool) -> Result<i32, ScanError> {
    loop {
        if let Some(status) = child.try_wait().map_err(|_| ScanError::Failed)? {
            return status.code().ok_or(ScanError::Failed);
        }
        if stopped() {
            // It only reads, so nothing is left half done. When it has ended by itself, this does nothing.
            let _ = child.kill();
            let _ = child.wait();
            return Err(ScanError::Cancelled);
        }
        thread::sleep(LOOK_EVERY);
    }
}

/// 0 means clean. 2 means a threat, and every error too, but then the text has the number of the error.
fn verdict(code: i32, said: &str) -> Result<Verdict, ScanError> {
    // The service is not running, or Defender is off.
    const OFF: [&str; 3] = ["0x800106ba", "0x80070422", "0x800704ec"];
    let said = said.to_lowercase();
    if OFF.iter().any(|number| said.contains(number)) {
        return Err(ScanError::NoAntivirus);
    }
    match code {
        0 => Ok(Verdict::Clean),
        2 if !said.contains("hr = 0x") => Ok(Verdict::Dangerous),
        _ => Err(ScanError::Failed),
    }
}

/// The newest version. Defender keeps each one in a folder of its own that only Windows can write to.
fn scanner() -> Option<PathBuf> {
    const NAME: &str = "MpCmdRun.exe";
    let versions = PathBuf::from(env::var_os("ProgramData")?).join(r"Microsoft\Windows Defender\Platform");
    let number = |folder: &PathBuf| -> Vec<u32> {
        let name = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
        name.split(['.', '-']).map(|part| part.parse().unwrap_or(0)).collect()
    };
    let folders = fs::read_dir(versions).into_iter().flatten().flatten().map(|entry| entry.path());
    let newest = folders.filter(|folder| folder.join(NAME).is_file()).max_by_key(number);
    let usual = || Some(PathBuf::from(env::var_os("ProgramFiles")?).join(r"Windows Defender").join(NAME));
    newest.map(|folder| folder.join(NAME)).or_else(usual).filter(|program| program.is_file())
}

#[cfg(test)]
#[path = "../../tests/unit/security/scan.rs"]
mod tests;
