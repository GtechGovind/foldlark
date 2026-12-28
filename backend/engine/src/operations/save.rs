//! Writes a small new file, such as a list of checksums.

use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
};

use backend_system::operations::OperationError;

/// Writes a file that must not be there yet, all of it or nothing.
pub fn write_new(path: &Path, content: &[u8]) -> Result<(), OperationError> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(content).map_err(|error| {
        drop(file);
        // Half a file is worse than none, and nobody else can have put anything into it.
        let _ = fs::remove_file(path);
        error.into()
    })
}
