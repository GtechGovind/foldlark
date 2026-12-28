//! How well the disk behind a drive is, from what the disk itself says and what Windows thinks of it.
//!
//! Windows calls every disk healthy that it knows nothing about, such as most USB drives. So "good" needs a disk that
//! answered for itself. Nothing here needs an administrator, reads the disk's content or wakes it.

use std::{ffi::c_void, fs::File, os::windows::io::AsRawHandle, path::Path};

use windows::Win32::{
    Foundation::HANDLE,
    Storage::FileSystem::FILE_DEVICE_DISK,
    System::{
        IO::DeviceIoControl,
        Ioctl::{
            IOCTL_STORAGE_PREDICT_FAILURE, IOCTL_STORAGE_QUERY_PROPERTY, NVMeDataTypeLogPage, PropertyStandardQuery,
            ProtocolTypeNvme, StorageDeviceProtocolSpecificProperty,
        },
        Power::GetDevicePowerState,
    },
};

use super::{
    DriveKind,
    device::{device_name, device_number, open_device},
    health::{Health, health},
    kind,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Condition {
    Good,
    /// It slows down until it is cooler.
    TooHot,
    /// It has done the work it was made for. It still works.
    WornOut,
    /// Something is wrong, and nobody says what.
    Problem,
    Failing,
    /// Asking would wake it.
    Asleep,
    /// The disk says nothing about itself.
    NotReported,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiskReport {
    pub condition: Condition,
    /// How much of its expected life is used, in percent. It can be more than 100.
    pub used: Option<u8>,
    /// In degrees Celsius.
    pub warmth: Option<i32>,
}

/// What is known about the disk of the drive at `root`, such as `C:\`. `None` when the drive is no disk of this PC,
/// such as a network drive or a disc. May take seconds.
pub fn disk_report(root: &Path) -> Option<DiskReport> {
    disk_reports(&[root]).pop().flatten()
}

/// The conditions of several drives, like [`disk_report`]. Windows is asked only once.
pub fn conditions(roots: &[&Path]) -> Vec<Option<Condition>> {
    disk_reports(roots).into_iter().map(|report| report.map(|report| report.condition)).collect()
}

fn disk_reports(roots: &[&Path]) -> Vec<Option<DiskReport>> {
    let is_disk = |root: &&Path| matches!(kind(root), DriveKind::Fixed | DriveKind::Removable);
    let disks: Vec<&Path> = roots.iter().copied().filter(is_disk).collect();
    let mut windows = if disks.is_empty() { Vec::new() } else { health(&disks) }.into_iter();
    roots.iter().map(|root| is_disk(root).then(|| report(root, windows.next().flatten()))).collect()
}

/// `windows` is what Windows thinks of the disk.
fn report(root: &Path, windows: Option<Health>) -> DiskReport {
    let silent = |condition| DiskReport { condition, used: None, warmth: None };
    let Some(disk) = disk_of(root) else { return silent(Condition::NotReported) };
    match is_awake(&disk) {
        Some(true) => {}
        Some(false) => return silent(Condition::Asleep),
        None => return silent(Condition::NotReported),
    }
    let log = own_log(&disk);
    DiskReport {
        condition: judge(windows, log.as_ref(), expects_failure(&disk)),
        used: log.as_ref().map(|log| log.used),
        warmth: log.and_then(|log| log.warmth),
    }
}

/// The whole disk, because a single drive on it does not know whether the disk is asleep.
fn disk_of(root: &Path) -> Option<File> {
    let device = device_number(&open_device(&device_name(root), 0).ok()?).ok()?;
    (device.kind == FILE_DEVICE_DISK.0).then_some(())?;
    open_device(&format!(r"\\.\PhysicalDrive{}", device.number), 0).ok()
}

/// `None` when Windows does not know.
fn is_awake(disk: &File) -> Option<bool> {
    let mut is_on = false.into();
    // SAFETY: the handle is open, and the answer outlives the call.
    unsafe { GetDevicePowerState(HANDLE(disk.as_raw_handle()), &raw mut is_on) }.as_bool().then(|| is_on.as_bool())
}

fn judge(windows: Option<Health>, log: Option<&Log>, expects_failure: Option<bool>) -> Condition {
    let warns = |bits: u8| log.is_some_and(|log| log.warnings & bits != 0);
    if windows == Some(Health::Bad) || warns(UNRELIABLE | READ_ONLY) || expects_failure == Some(true) {
        Condition::Failing
    } else if warns(LITTLE_SPARE) || log.is_some_and(|log| log.used >= 100) {
        Condition::WornOut
    } else if windows == Some(Health::Warning) || warns(NO_BACKUP | MEMORY_REGION) {
        Condition::Problem
    } else if warns(TEMPERATURE) {
        Condition::TooHot
    } else if log.is_some() || (windows == Some(Health::Good) && expects_failure == Some(false)) {
        Condition::Good
    } else {
        Condition::NotReported
    }
}

// The warnings of an NVMe disk, one bit each.
const LITTLE_SPARE: u8 = 1;
const TEMPERATURE: u8 = 1 << 1;
const UNRELIABLE: u8 = 1 << 2;
const READ_ONLY: u8 = 1 << 3;
const NO_BACKUP: u8 = 1 << 4;
const MEMORY_REGION: u8 = 1 << 5;

/// The parts we use of the health log that every NVMe disk keeps.
#[derive(Debug, PartialEq, Eq)]
struct Log {
    warnings: u8,
    warmth: Option<i32>,
    used: u8,
}

/// The number of the health log in the NVMe standard, and its size.
const HEALTH_LOG: u32 = 2;
const LOG_SIZE: usize = 512;
/// Two numbers come before the description of the log, in the question and in the answer.
const BEFORE: usize = 8;
const DESCRIPTION: usize = 40;

/// `None` for every disk that is not NVMe, and for those that hide it, as many USB cases do.
fn own_log(disk: &File) -> Option<Log> {
    let mut question = [0_u8; BEFORE + DESCRIPTION];
    let numbers = [
        StorageDeviceProtocolSpecificProperty.0.cast_unsigned(),
        PropertyStandardQuery.0.cast_unsigned(),
        ProtocolTypeNvme.0.cast_unsigned(),
        NVMeDataTypeLogPage.0.cast_unsigned(),
        HEALTH_LOG,
        0,
        DESCRIPTION as u32,
        LOG_SIZE as u32,
    ];
    for (place, number) in question.as_chunks_mut::<4>().0.iter_mut().zip(numbers) {
        *place = u32::to_le_bytes(number);
    }
    let mut answer = [0_u8; BEFORE + DESCRIPTION + LOG_SIZE];
    let written = ask(disk, IOCTL_STORAGE_QUERY_PROPERTY, &question, &mut answer)?;
    read_log(answer.get(BEFORE..written)?)
}

/// `answer` begins with the description, which says where the log is.
fn read_log(answer: &[u8]) -> Option<Log> {
    let number = |at: usize| Some(u32::from_le_bytes(answer.get(at..at + 4)?.try_into().ok()?) as usize);
    let (start, length) = (number(16)?, number(20)?);
    let log = answer.get(start..start.checked_add(LOG_SIZE)?)?;
    // Made-up disks of virtual machines send only zeros.
    if length < LOG_SIZE || log.iter().all(|byte| *byte == 0) {
        return None;
    }
    // In kelvin. A few disks send nonsense.
    let warmth = i32::from(u16::from_le_bytes([log[1], log[2]])) - 273;
    Some(Log { warnings: log[0], warmth: (-40..=150).contains(&warmth).then_some(warmth), used: log[5] })
}

/// What SATA disks say. `None` when it is not known.
fn expects_failure(disk: &File) -> Option<bool> {
    // One number, and room for what the maker adds.
    let mut answer = [0_u8; 4 + LOG_SIZE];
    let written = ask(disk, IOCTL_STORAGE_PREDICT_FAILURE, &[], &mut answer)?;
    (written >= 4).then(|| answer[..4] != [0; 4])
}

/// Returns how much of `answer` was filled.
fn ask(disk: &File, code: u32, question: &[u8], answer: &mut [u8]) -> Option<usize> {
    let mut written = 0;
    // SAFETY: both buffers outlive the call and are passed with their sizes.
    unsafe {
        DeviceIoControl(
            HANDLE(disk.as_raw_handle()),
            code,
            (!question.is_empty()).then(|| question.as_ptr().cast::<c_void>()),
            question.len() as u32,
            Some(answer.as_mut_ptr().cast::<c_void>()),
            answer.len() as u32,
            Some(&raw mut written),
            None,
        )
    }
    .ok()?;
    Some((written as usize).min(answer.len()))
}

#[cfg(test)]
#[path = "../../tests/unit/drives/condition.rs"]
mod tests;
