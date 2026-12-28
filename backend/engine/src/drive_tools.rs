//! Mounting disk images, and the tools of Windows for a drive.

use std::{io, path::PathBuf};

pub use backend_system::drives::{DriveTool, can_format, is_image};
use backend_system::{
    drives::{MountError, mount, open_tool, opens_as_drive},
    shell::{self, ShellError, Verb},
};

use crate::{Engine, Running, drives::Drives, menus::Menus};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mounting {
    /// Its new drive.
    Done(PathBuf),
    /// Windows asked for an administrator and mounts it by itself, or another program opens it.
    Elsewhere,
    /// A short fixed reason.
    Failed(&'static str),
}

impl Engine {
    /// Shows the inside of a disc or disk image as a drive.
    pub fn mount(&self, image: PathBuf) -> io::Result<Running<Mounting>> {
        let menus = self.menus.clone();
        Running::start("mount", move |events, _| _ = events.send(mount_image(image, &menus)))
    }

    /// Like a double-click in File Explorer: mounts the image, unless the user opens such files with another program.
    pub fn open_image(&self, image: PathBuf) -> io::Result<Running<Mounting>> {
        let menus = self.menus.clone();
        Running::start("open image", move |events, _| {
            events.send(if opens_as_drive(&image) { mount_image(image, &menus) } else { told(shell::open(&image)) });
        })
    }
}

impl Drives {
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

fn mount_image(image: PathBuf, menus: &Menus) -> Mounting {
    match mount(&image) {
        Ok(root) => Mounting::Done(root),
        // Windows asks the user, and only its own program may do it then.
        Err(MountError::NeedsAdmin) => match menus.run_now(image, Verb::Mount) {
            Some(code) => Mounting::Failed(code),
            None => Mounting::Elsewhere,
        },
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
