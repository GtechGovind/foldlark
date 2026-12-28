//! Takes drives out safely.

use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};

pub use backend_system::drives::EjectError;
pub use backend_system::drives::Health;
use backend_system::drives::{Protection, can_eject, eject, health, protection};

use crate::{Engine, Running, drives::Drives};

/// How often we look whether the copy that uses the drive has ended.
const CHECK: Duration = Duration::from_millis(200);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ejecting {
    /// Files are still being copied to it or from it. It goes when they are done.
    WaitsForWork,
    /// It can be taken out now.
    Done,
    Failed(EjectError),
}

impl Engine {
    /// Ejects the drive at `root`, such as `E:\`. Dropping the job stops the wait for a running copy.
    pub fn eject(&self, root: PathBuf) -> io::Result<Running<Ejecting>> {
        let (operations, search) = (self.operations.clone(), self.search.clone());
        Running::start("eject", move |events, cancel| {
            let Ok(stop) = cancel.signal() else { return };
            if operations.uses(&root) {
                events.send(Ejecting::WaitsForWork);
                while operations.uses(&root) {
                    if stop.wait(CHECK) {
                        return;
                    }
                }
            }
            if can_eject(&root) {
                search.let_go(&root);
            }
            let result = eject_now(&root);
            if result.is_err() {
                // The index let go of the drive, and it stays.
                search.look_at_drives();
            }
            events.send(result.map_or_else(Ejecting::Failed, |()| Ejecting::Done));
        })
    }
}

/// What can be said about a drive beside its name and space.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Care {
    pub root: PathBuf,
    pub can_eject: bool,
    /// What BitLocker says. `None` until it is known, and where Windows does not say.
    pub protection: Option<Protection>,
    /// `None` until it is known, and where Windows does not say.
    pub health: Option<Health>,
}

impl Drives {
    /// Whether the drive at `root` can be taken out. Asks no disk, so the window may call it.
    pub fn can_eject(&self, root: &Path) -> bool {
        can_eject(root)
    }

    /// Sends one list for all `roots` at once, and a second one when Windows has told their health and protection.
    pub fn care(&self, roots: Vec<PathBuf>) -> io::Result<Running<Vec<Care>>> {
        Running::start("drive care", move |events, _| {
            let care = |root: &PathBuf| Care {
                root: root.clone(),
                can_eject: can_eject(root),
                protection: None,
                health: None,
            };
            let mut list: Vec<Care> = roots.iter().map(care).collect();
            if !events.send(list.clone()) {
                return;
            }
            let roots: Vec<&Path> = roots.iter().map(PathBuf::as_path).collect();
            for (care, health) in list.iter_mut().zip(health(&roots)) {
                care.health = health;
                care.protection = protection(&care.root);
            }
            events.send(list);
        })
    }
}

/// Tests must never take out a real drive.
fn eject_now(root: &Path) -> Result<(), EjectError> {
    if cfg!(test) { Err(EjectError::BuiltIn) } else { eject(root) }
}

#[cfg(test)]
#[path = "../tests/unit/eject.rs"]
mod tests;
