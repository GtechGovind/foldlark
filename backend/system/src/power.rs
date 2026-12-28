//! Whether work that can wait should wait: on battery, or while other programs need the processor.

use std::time::{Duration, Instant};

use windows::Win32::{
    Foundation::FILETIME,
    System::{
        Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
        Threading::{GetCurrentProcess, GetProcessTimes, GetSystemTimes},
    },
};

/// Other programs use more than this share of all processors.
const BUSY: f64 = 0.4;
/// Over less time than this the share says little.
const LEAST: Duration = Duration::from_millis(500);

/// The PC runs on battery. False when Windows does not know.
pub fn is_on_battery() -> bool {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: `status` is the structure that Windows fills.
    unsafe { GetSystemPowerStatus(&mut status) }.is_ok() && status.ACLineStatus == 0
}

/// Compares what the processors did since the last look.
pub struct Processor {
    last: Option<(Instant, Times)>,
    is_busy: bool,
}

/// In steps of 100 nanoseconds, over all processors.
#[derive(Clone, Copy)]
struct Times {
    all: u64,
    idle: u64,
    own: u64,
}

impl Processor {
    pub fn new() -> Self {
        Self { last: read().map(|times| (Instant::now(), times)), is_busy: false }
    }

    /// Whether other programs keep the processors busy. Cheap enough to ask after every file.
    pub fn is_busy(&mut self) -> bool {
        if self.last.is_none_or(|(at, _)| at.elapsed() >= LEAST)
            && let Some(now) = read()
            && let Some((_, before)) = self.last.replace((Instant::now(), now))
        {
            self.is_busy = share_of_others(before, now) > BUSY;
        }
        self.is_busy
    }
}

impl Default for Processor {
    fn default() -> Self {
        Self::new()
    }
}

fn share_of_others(before: Times, now: Times) -> f64 {
    let since = |time: fn(&Times) -> u64| time(&now).saturating_sub(time(&before));
    let others =
        since(|times| times.all).saturating_sub(since(|times| times.idle)).saturating_sub(since(|times| times.own));
    others as f64 / since(|times| times.all).max(1) as f64
}

fn read() -> Option<Times> {
    let [mut idle, mut kernel, mut user, mut own_kernel, mut own_user, mut unused] = [FILETIME::default(); 6];
    // SAFETY: all pointers are to locals, and the handle of our own process needs no closing.
    unsafe {
        GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()?;
        let (started, ended) = (&raw mut unused, &raw mut unused);
        GetProcessTimes(GetCurrentProcess(), started, ended, &mut own_kernel, &mut own_user).ok()?;
    }
    let number = |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    // The time in the kernel holds the idle time too.
    Some(Times { all: number(kernel) + number(user), idle: number(idle), own: number(own_kernel) + number(own_user) })
}

#[cfg(test)]
#[path = "../tests/unit/power.rs"]
mod tests;
