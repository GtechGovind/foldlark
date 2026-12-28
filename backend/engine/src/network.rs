//! Signing in to other PCs, and network folders with a drive letter.

use std::{io, path::PathBuf, time::Duration};

use backend_system::{
    network::{ConnectError, disconnect, map_drive, share_folder, sign_in},
    shell::ShellError,
};

use crate::{Engine, Running};

/// How often we look whether the copy that uses the drive has ended.
const CHECK: Duration = Duration::from_millis(200);

/// Places on other PCs.
#[derive(Clone, Copy)]
pub struct Network;

/// How a question in a window of Windows ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connecting {
    Done,
    /// The user closed the window.
    Cancelled,
    /// A short fixed reason.
    Failed(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disconnecting {
    /// Files are still being copied to it or from it. It goes when they are done.
    WaitsForWork,
    Done,
    /// Files on it are open in a program. Asking again with `force` takes it away all the same.
    InUse,
    /// A short fixed reason.
    Failed(&'static str),
}

impl Network {
    /// Opens the window of Windows in which a folder is shared with others in the network. Sends an error code when it
    /// did not open.
    pub fn share(&self, folder: PathBuf) -> io::Result<Running<&'static str>> {
        Running::start("share folder", move |events, _| {
            if let Err(error) = share_folder(&folder)
                && error != ShellError::Cancelled
            {
                events.send(error.code());
            }
        })
    }

    /// Asks for a name and password in the window of Windows. We never see them.
    pub fn sign_in(&self, folder: PathBuf) -> io::Result<Running<Connecting>> {
        Running::start("sign in", move |events, _| _ = events.send(ended(sign_in(&folder))))
    }

    /// Opens the window of Windows that gives a network folder a drive letter.
    pub fn map_drive(&self, folder: Option<PathBuf>) -> io::Result<Running<Connecting>> {
        Running::start("map drive", move |events, _| _ = events.send(ended(map_drive(folder.as_deref()))))
    }
}

fn ended(result: Result<(), ConnectError>) -> Connecting {
    match result {
        Ok(()) => Connecting::Done,
        Err(ConnectError::Cancelled) => Connecting::Cancelled,
        Err(error) => Connecting::Failed(error.code()),
    }
}

impl Engine {
    /// Takes the letter of a network drive away. Running copies end first, and folders that are open here are closed.
    /// With `force`, other programs lose what they did not save on it.
    pub fn disconnect(&self, root: PathBuf, force: bool) -> io::Result<Running<Disconnecting>> {
        let (operations, far) = (self.operations.clone(), self.files.far.clone());
        Running::start("disconnect", move |events, cancel| {
            let Ok(stop) = cancel.signal() else { return };
            if operations.uses(&root) {
                events.send(Disconnecting::WaitsForWork);
                while operations.uses(&root) {
                    if stop.wait(CHECK) {
                        return;
                    }
                }
            }
            let _let_go = far.let_go(&root);
            events.send(match disconnect(&root, force) {
                Ok(()) => {
                    far.forget(&root);
                    Disconnecting::Done
                }
                Err(ConnectError::InUse) => Disconnecting::InUse,
                Err(error) => Disconnecting::Failed(error.code()),
            });
        })
    }
}
