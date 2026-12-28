//! What Windows thinks of the state of each disk.

use std::{path::Path, thread};

use windows::{
    Win32::System::{
        Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoSetProxyBlanket,
            CoUninitialize, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
        },
        Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE},
        Variant::{VARIANT, VariantClear, VariantToUInt32WithDefault},
        Wmi::{IWbemClassObject, IWbemLocator, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WbemLocator},
    },
    core::{BSTR, PCWSTR, w},
};

use super::device::{device_name, device_number, open_device};

/// How long one answer may take, in milliseconds.
const LIMIT: i32 = 5000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Good,
    /// It works, but a copy of everything on it is a good idea now.
    Warning,
    /// It is failing.
    Bad,
}

/// The health of the disk each drive is on. `None` where Windows does not say.
pub fn health(roots: &[&Path]) -> Vec<Option<Health>> {
    let numbers: Vec<Option<u32>> =
        roots.iter().map(|root| Some(device_number(&open_device(&device_name(root), 0).ok()?).ok()?.number)).collect();
    // Nobody waits longer than the limits below, and without an answer no drive has a hint.
    let disks = thread::Builder::new().name("disk health".into()).spawn(ask_on_own_thread).ok();
    let disks = disks.and_then(|disks| disks.join().ok()?).unwrap_or_default();
    let of = |number: Option<u32>| disks.iter().find(|(disk, _)| Some(*disk) == number).and_then(|(_, health)| *health);
    numbers.into_iter().map(of).collect()
}

/// This part of Windows calls back on other threads, so it needs the kind of apartment that allows that.
fn ask_on_own_thread() -> Option<Vec<(u32, Option<Health>)>> {
    // SAFETY: a new thread has no apartment yet. It is closed after all COM use.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().ok()?;
        // The error must go first, because it may belong to the part of Windows that is closed here.
        let disks = ask_windows().ok();
        CoUninitialize();
        disks
    }
}

/// The number and the health of every disk.
fn ask_windows() -> windows::core::Result<Vec<(u32, Option<Health>)>> {
    let mut disks = Vec::new();
    // SAFETY: this thread has COM. All values outlive their calls.
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let nothing = BSTR::new();
        let place = BSTR::from(r"ROOT\Microsoft\Windows\Storage");
        let services = locator.ConnectServer(&place, &nothing, &nothing, &nothing, 0, &nothing, None)?;
        // Without this Windows answers that we may not know.
        CoSetProxyBlanket(
            &services,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )?;
        let question = BSTR::from("SELECT DeviceId, HealthStatus FROM MSFT_PhysicalDisk");
        let flags = WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY;
        let answers = services.ExecQuery(&BSTR::from("WQL"), &question, flags, None)?;
        loop {
            let (mut next, mut count) = ([None], 0);
            answers.Next(LIMIT, &mut next, &raw mut count).ok()?;
            let [Some(disk)] = next else { return Ok(disks) };
            if let Some(number) = number(&disk, w!("DeviceId")) {
                let health = self::number(&disk, w!("HealthStatus"));
                disks.push((number, health.and_then(meaning)));
            }
        }
    }
}

fn number(disk: &IWbemClassObject, name: PCWSTR) -> Option<u32> {
    let mut value = VARIANT::default();
    // SAFETY: the name ends with a zero, and `value` is freed after its last use.
    unsafe {
        disk.Get(name, 0, &raw mut value, None, None).ok()?;
        let number = VariantToUInt32WithDefault(&raw const value, u32::MAX);
        let _ = VariantClear(&raw mut value);
        (number != u32::MAX).then_some(number)
    }
}

fn meaning(status: u32) -> Option<Health> {
    match status {
        0 => Some(Health::Good),
        1 => Some(Health::Warning),
        2 => Some(Health::Bad),
        _ => None,
    }
}

#[cfg(test)]
#[path = "../../tests/unit/drives/health.rs"]
mod tests;
