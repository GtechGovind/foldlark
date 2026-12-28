//! Mounting disk images, and the tools of Windows for a drive.

use std::{
    io,
    path::{Path, PathBuf},
};

pub use backend_system::drives::{DriveTool, can_format, is_image};
use backend_system::{
    drives::{MountError, mount, open_tool, opens_as_drive},
    shell::{self, ShellError},
};

use crate::{Running, drives::Drives};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mounting {
    /// Its new drive.
    Done(PathBuf),
    /// Windows asked for an administrator and mounts it by itself, or another program opens it.
    Elsewhere,
    /// A short fixed reason.
    Failed(&'static str),
}

impl Drives {
    /// Shows the inside of a disc or disk image as a drive.
    pub fn mount(&self, image: PathBuf) -> io::Result<Running<Mounting>> {
        Running::start("mount", move |events, _| _ = events.send(mount_image(&image)))
    }

    /// Like a double-click in File Explorer: mounts the image, unless the user opens such files with another program.
    pub fn open_image(&self, image: PathBuf) -> io::Result<Running<Mounting>> {
        Running::start("open image", move |events, _| {
            events.send(if opens_as_drive(&image) { mount_image(&image) } else { told(shell::open(&image)) });
        })
    }

    /// Opens a tool of Windows for the drive at `root`. Sends an error code when it did not open.
    pub fn open_tool(&self, root: PathBuf, tool: DriveTool) -> io::Result<Running<&'static str>> {
        Running::start("drive tool", move |events, _| {
            if let Err(error) = open_tool(&root, tool)
                && error != ShellError::Cancelled
            {
                events.send(error.code());
            }
        })
    }
}

fn mount_image(image: &Path) -> Mounting {
    match mount(image) {
        Ok(root) => Mounting::Done(root),
        // Windows asks the user, and only its own program may do it then.
        Err(MountError::NeedsAdmin) => told(shell::run_verb(image, shell::Verb::Mount)),
        Err(error) => Mounting::Failed(error.code()),
    }
}

fn told(result: Result<(), ShellError>) -> Mounting {
    match result {
        Ok(()) | Err(ShellError::Cancelled) => Mounting::Elsewhere,
        Err(error) => Mounting::Failed(error.code()),
    }
}

#[cfg(test)]
#[path = "../tests/unit/drive_tools.rs"]
mod tests;
