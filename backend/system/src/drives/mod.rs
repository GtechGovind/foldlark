//! Drives and their free space.
//!
//! Each drive is asked on its own thread, so a sleeping or dead one never makes the others wait.

mod bitlocker;
mod blockers;
mod burner;
mod condition;
mod detach;
mod device;
mod eject;
mod health;
mod image;
mod leaving;
mod linux;
mod mounted;
mod network;
mod phone;
mod speed;
mod tools;
mod versions;
mod watch;

pub use bitlocker::{Protection, lock, protection, unlock};
pub use burner::{burn_folder, can_burn, open_burner};
pub use condition::{Condition, DiskReport, conditions, disk_report};
pub use eject::{EjectError, can_eject, eject};
pub use image::{MountError, is_image, mount, opens_as_drive};
pub use leaving::Leaving;
pub use linux::{
    Permissions, default_linux_folder, linux_path, linux_permissions, linux_root, linux_systems, watch_linux_systems,
    wsl,
};
pub use network::on_network;
pub use phone::{OpenPhone, Phone, PhoneItem, has_camera_folder, list_phones};
pub use speed::{Speed, WorkDrive, work_drive};
pub use tools::{DriveTool, can_format, open_tool};
pub use versions::{Version, versions};
pub use watch::{watch_devices, watch_drives};

use crate::{
    folders::{FolderError, long_path},
    shell::rules,
};
use backend_core::logs::{Job, events};
use mounted::mounted_folders;
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{RecvTimeoutError, Sender, channel},
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW},
        System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetThreadErrorMode},
    },
    core::{Error, HSTRING},
};

/// A sleeping disk may need this long to start turning.
const ANSWER_LIMIT: Duration = Duration::from_secs(20);
/// How often we check whether to stop.
const CHECK: Duration = Duration::from_millis(50);

/// One drive with a letter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drive {
    /// Such as `C:\`.
    pub root: PathBuf,
    pub kind: DriveKind,
    pub state: DriveState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveKind {
    /// Not known yet.
    Unknown,
    Fixed,
    Removable,
    Network,
    Disc,
    Memory,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DriveState {
    /// Asked, but it has not answered yet. It may be asleep.
    Waiting,
    Ready(Volume),
    /// `DriveGone` means it is empty: no disc or card.
    Unavailable(FolderError),
    /// Gave no answer in 20 seconds.
    NotAnswering,
}

/// What a drive holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Volume {
    /// Often empty. The user sees "Local disk" or similar then.
    pub name: String,
    pub file_system: String,
    pub space: Space,
}

/// Bytes on a drive, as far as this user may use them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Space {
    pub total: u64,
    pub free: u64,
}

/// Sends every drive at once as `Waiting`, then each again as its answers arrive.
///
/// Those an administrator hides are left out. Ends when all have answered, after 20 seconds, or when `stopped`. Logs `drives.list`, so the caller must not.
pub fn list_drives(stopped: &dyn Fn() -> bool, on_drive: &mut dyn FnMut(Drive)) -> Result<(), FolderError> {
    let job = Job::start(events::DRIVES_LIST);
    let letters = letters();
    if letters == 0 {
        let error = FolderError::from(Error::from_thread());
        job.failed(error.code());
        return Err(error);
    }
    let roots = (b'A'..=b'Z').filter(|letter| letters & bit(*letter) != 0);
    let hidden = rules::Drives::hidden();
    let roots = roots.map(|letter| PathBuf::from(format!(r"{}:\", char::from(letter))));
    let roots: Vec<PathBuf> = roots.filter(|root| !hidden.have(root)).collect();
    let count = roots.len() as u64;
    if ask_all(roots, ask, ANSWER_LIMIT, stopped, on_drive) {
        job.done(Some(count));
    }
    Ok(())
}

/// Like [`list_drives`], for drives that open as a folder. Ends without a word when there are none.
pub fn list_mounted(stopped: &dyn Fn() -> bool, on_drive: &mut dyn FnMut(Drive)) {
    ask_all(mounted_folders(), ask, ANSWER_LIMIT, stopped, on_drive);
}

/// The space on the drive that holds `folder`, network folders included. May wait for a sleeping drive.
pub fn space(folder: &Path) -> Result<Space, FolderError> {
    let mut path = long_path(folder)?;
    // Windows needs the last `\` for network folders.
    path.push("");
    let mut space = Space::default();
    // SAFETY: both pointers are to numbers that outlive the call.
    unsafe {
        GetDiskFreeSpaceExW(&HSTRING::from(path.as_path()), Some(&mut space.free), Some(&mut space.total), None)?
    };
    Ok(space)
}

/// Stops Windows from opening a "no disk" window when this thread asks an empty drive.
pub(crate) fn hide_no_disk_window() {
    // SAFETY: changes this thread only. If it fails, the worst case is that window.
    let _ = unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, None) };
}

/// Whether a drive has this letter now. Never waits for the drive.
pub(crate) fn has_letter(letter: u8) -> bool {
    letters() & bit(letter) != 0
}

/// One bit for each drive letter, `A` first.
fn letters() -> u32 {
    // SAFETY: takes nothing and only returns a number.
    unsafe { GetLogicalDrives() }
}

fn bit(letter: u8) -> u32 {
    1 << (letter.to_ascii_uppercase().saturating_sub(b'A') & 31)
}

/// Returns false when `stopped` ended it.
fn ask_all(
    roots: Vec<PathBuf>,
    ask: fn(Drive, &Sender<Drive>),
    limit: Duration,
    stopped: &dyn Fn() -> bool,
    on_drive: &mut dyn FnMut(Drive),
) -> bool {
    let (sender, answers) = channel();
    let mut waiting = Vec::new();
    for root in roots {
        let mut drive = Drive { root, kind: DriveKind::Unknown, state: DriveState::Waiting };
        let (asked, sender) = (drive.clone(), sender.clone());
        // Nobody joins the thread. When a dead drive never answers, it ends whenever Windows gives up.
        if thread::Builder::new().name("drive".into()).spawn(move || ask(asked, &sender)).is_err() {
            drive.state = DriveState::Unavailable(FolderError::Other);
        } else {
            waiting.push(drive.clone());
        }
        on_drive(drive);
    }
    let started = Instant::now();
    while !waiting.is_empty() && started.elapsed() < limit {
        if stopped() {
            return false;
        }
        match answers.recv_timeout(CHECK) {
            Ok(drive) => {
                waiting.retain(|other| other.root != drive.root);
                if drive.state == DriveState::Waiting {
                    waiting.push(drive.clone());
                }
                on_drive(drive);
            }
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {}
        }
    }
    for drive in waiting {
        on_drive(Drive { state: DriveState::NotAnswering, ..drive });
    }
    true
}

/// Sends the kind first, because the rest may take long. A closed channel means nobody waits any more.
fn ask(mut drive: Drive, answers: &Sender<Drive>) {
    hide_no_disk_window();
    drive.kind = kind(&drive.root);
    let _ = answers.send(drive.clone());
    drive.state = volume(&drive.root).map_or_else(DriveState::Unavailable, DriveState::Ready);
    let _ = answers.send(drive);
}

fn kind(root: &Path) -> DriveKind {
    // SAFETY: the text lives until the call returns.
    match unsafe { GetDriveTypeW(&HSTRING::from(root)) } {
        2 => DriveKind::Removable,
        3 => DriveKind::Fixed,
        4 => DriveKind::Network,
        5 => DriveKind::Disc,
        6 => DriveKind::Memory,
        _ => DriveKind::Unknown,
    }
}

/// What the drive at `root` holds. May wait for a sleeping drive.
pub fn volume(root: &Path) -> Result<Volume, FolderError> {
    // The longest name Windows returns here, and its closing zero.
    let mut name = [0; 261];
    let mut file_system = [0; 261];
    // SAFETY: the bindings pass each buffer with its length, and the text lives until the call returns.
    unsafe {
        let root = HSTRING::from(root);
        GetVolumeInformationW(&root, Some(&mut name), None, None, None, Some(&mut file_system))?;
    }
    Ok(Volume { name: text(&name), file_system: text(&file_system), space: space(root)? })
}

fn text(units: &[u16]) -> String {
    String::from_utf16_lossy(units.split(|unit| *unit == 0).next().unwrap_or_default())
}

#[cfg(test)]
#[path = "../../tests/unit/drives.rs"]
mod tests;
