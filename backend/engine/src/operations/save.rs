//! Writes a small new file, such as a list of checksums. Undo takes it away again.

use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
};

use backend_core::{
    items::ItemKind,
    operations::{Step, journal::OperationKind, names::keep_both_name},
};
use backend_system::operations::OperationError;

use super::{look, work::Worker};

impl Worker<'_> {
    /// Never replaces a file: when the name is taken, the new one gets a number.
    pub fn save(&mut self, inside: &Path, name: &str, content: &[u8]) {
        let taken = |name: &str| !matches!(look::look(&inside.join(name)), Ok(None));
        let name = if taken(name) { keep_both_name(name, ItemKind::File, &taken) } else { name.to_owned() };
        let path = inside.join(name);
        if !self.begin(OperationKind::New) {
            return;
        }
        let step = Step::New { path: path.clone(), kind: ItemKind::File };
        let Some(ids) = self.plan(std::slice::from_ref(&step)) else { return };
        match write_new(&path, content) {
            Ok(()) => {
                self.mark(ids[0], &step, None);
                self.summary.done = 1;
                self.summary.made = Some(path);
            }
            Err(error) => {
                self.forget(&ids);
                self.fail(&path, None, error.code());
            }
        }
    }
}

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

#[cfg(test)]
#[path = "../../tests/unit/operations/save.rs"]
mod tests;
