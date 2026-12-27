//! Opens files and folders in a code editor.

use std::{path::PathBuf, process::Command};

use super::{ShellError, launch::logged};
use crate::{apps::editor_for, operations::shell_path};

/// Opens `items` together in the editor with the short name `chosen`, or in the first one found.
pub fn open_in_editor(items: &[PathBuf], chosen: &str) -> Result<(), ShellError> {
    logged(|| {
        let mut has_folder = false;
        for item in items {
            has_folder |= item.metadata()?.is_dir();
        }
        let (_, program) = editor_for(chosen, has_folder).ok_or(ShellError::NoApp)?;
        // Whole paths start with a letter or a backslash, so none can be taken for an option.
        let paths: Vec<_> = items.iter().map(|item| shell_path(item)).collect::<Result<_, _>>()?;
        Command::new(program).args(paths).spawn()?;
        Ok(())
    })
}

#[cfg(test)]
#[path = "../../tests/unit/shell/editor.rs"]
mod tests;
