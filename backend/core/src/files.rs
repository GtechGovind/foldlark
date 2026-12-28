//! Writes the small files of the app, such as the settings.

use std::{
    fs::{self, File},
    io::{self, ErrorKind, Write},
    path::Path,
};

/// Writes `path` anew, so that a power cut leaves either the old file or the new one.
pub fn replace_file(path: &Path, text: &[u8]) -> io::Result<()> {
    let mut new = path.as_os_str().to_owned();
    new.push(".new");
    let write = || {
        let mut file = File::create(&new)?;
        file.write_all(text)?;
        // Without this, a power cut could leave the new name with empty content.
        file.sync_all()?;
        drop(file);
        fs::rename(&new, path)
    };
    write().inspect_err(|_| {
        // Whatever is left of it is of no use.
        let _ = fs::remove_file(&new);
    })
}

/// A short fixed reason, for the log and the message.
pub fn error_code(error: &io::Error) -> &'static str {
    match error.kind() {
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => "access_denied",
        ErrorKind::StorageFull => "disk_full",
        _ => "failed",
    }
}

#[cfg(test)]
#[path = "../tests/unit/files.rs"]
mod tests;
