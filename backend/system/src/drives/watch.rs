//! Notices when drives come and go.

use super::letters;
use std::{thread, time::Duration};

/// Asking Windows for the letters takes about a millionth of a second and touches no drive.
/// It also sees network drives, which the "device changed" messages leave out.
const CHECK: Duration = Duration::from_millis(250);

/// Calls `on_change` once at the start and again each time a drive comes or goes, until `stopped`.
///
/// List the drives on another thread, because a slow drive would delay the next notice.
pub fn watch_drives(stopped: &dyn Fn() -> bool, on_change: &mut dyn FnMut()) {
    watch(&letters, stopped, on_change);
}

fn watch(letters: &dyn Fn() -> u32, stopped: &dyn Fn() -> bool, on_change: &mut dyn FnMut()) {
    let mut last = None;
    while !stopped() {
        let now = Some(letters());
        if now != last {
            last = now;
            on_change();
        }
        thread::sleep(CHECK);
    }
}

#[cfg(test)]
#[path = "../../tests/unit/drives/watch.rs"]
mod tests;
