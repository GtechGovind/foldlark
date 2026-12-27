//! Our program in a fixed place of the user, and whether it starts with Windows.
//!
//! Windows must find the program that opens folders. A build folder or a download can be moved or
//! deleted, so what we register is always this copy.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use windows::{
    Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_UserProgramFiles, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
    },
    core::Result,
};

use super::registry::{Key, Value};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "RustExplorer";
/// Not "explorer.exe", so that nobody mistakes it for the one of Windows.
const FILE: &str = "RustExplorer.exe";
/// Lies beside the program, for when the app does not start any more.
const WAY_BACK: &str = "Give folders back to File Explorer.cmd";
/// What the installer puts beside the program.
const UNINSTALLER: &str = "unins000.exe";
const WAY_BACK_SCRIPT: &str = include_str!("../../../../installer/give-back.cmd");

/// Where the copy belongs: `%LOCALAPPDATA%\Programs\RustExplorer\RustExplorer.exe`.
pub fn installed_program() -> Result<PathBuf> {
    // SAFETY: Windows allocates the text. It is copied and then freed once.
    let programs = unsafe {
        let text = SHGetKnownFolderPath(&FOLDERID_UserProgramFiles, KF_FLAG_DEFAULT, None)?;
        let programs = text.to_string();
        CoTaskMemFree(Some(text.0.cast_const().cast()));
        programs.map_err(windows::core::Error::from)?
    };
    Ok(Path::new(&programs).join(NAME).join(FILE))
}

/// Copies `from` to `to`, also while `to` runs. Does nothing when `to` is the same or newer.
pub fn install(from: &Path, to: &Path) -> io::Result<()> {
    let Some(folder) = to.parent() else { return Err(io::ErrorKind::InvalidInput.into()) };
    let made = |file: &Path| fs::metadata(file)?.modified();
    if from == to || made(to).is_ok_and(|to| made(from).is_ok_and(|from| from <= to)) {
        return Ok(());
    }
    fs::create_dir_all(folder)?;
    remove_old(folder);
    fs::write(folder.join(WAY_BACK), WAY_BACK_SCRIPT)?;
    let new = folder.join("new");
    fs::copy(from, &new)?;
    // A program that runs cannot be replaced, but it can get another name.
    let old = folder.join(format!("old-{}", std::process::id()));
    let moved = to.exists();
    if moved {
        fs::rename(to, &old)?;
    }
    let placed = fs::rename(&new, to);
    if placed.is_err() && moved {
        // Better the old program than none.
        let _ = fs::rename(&old, to);
    }
    remove_old(folder);
    placed
}

/// Removes the copy. One that still runs stays, and so does a folder with anything else in it.
/// A program that the installer put there is left to its uninstaller.
pub fn uninstall(program: &Path) {
    if program.with_file_name(UNINSTALLER).exists() {
        return;
    }
    if fs::remove_file(program).is_ok()
        && let Some(folder) = program.parent()
    {
        let _ = fs::remove_file(folder.join(WAY_BACK));
        remove_old(folder);
        let _ = fs::remove_dir(folder);
    }
}

/// Earlier programs that ran while they were replaced. Those that still run stay for the next time.
fn remove_old(folder: &Path) {
    let Ok(files) = fs::read_dir(folder) else { return };
    for file in files.flatten().filter(|file| file.file_name().to_string_lossy().starts_with("old-")) {
        let _ = fs::remove_file(file.path());
    }
}

/// Starts `program` without a window when the user signs in, or no longer.
pub fn start_with_windows(root: &Key, program: &Path, on: bool) -> Result<()> {
    if on {
        root.write(RUN, NAME, Some(&run_value(program)))
    } else if starts_with_windows(root, program)? {
        root.write(RUN, NAME, None)
    } else {
        Ok(())
    }
}

pub fn starts_with_windows(root: &Key, program: &Path) -> Result<bool> {
    Ok(root.read(RUN, NAME)? == Some(run_value(program)))
}

fn run_value(program: &Path) -> Value {
    Value::text(&format!("\"{}\" --background", program.display()))
}

#[cfg(test)]
#[path = "../../tests/unit/shell/program.rs"]
mod tests;
