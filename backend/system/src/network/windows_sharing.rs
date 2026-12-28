//! Whether Windows' own "Nearby sharing" takes files from others. We only read it: the user changes it in the
//! settings of Windows.

use crate::shell::registry::Key;

const PLACE: &str = r"Software\Microsoft\Windows\CurrentVersion\CDP";
const VALUE: &str = "NearShareChannelUserAuthzPolicy";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Receiving {
    Off,
    /// Only from devices with the same Microsoft account.
    OwnDevices,
    Everyone,
}

pub fn receiving() -> Receiving {
    meaning(Key::of_user().read(PLACE, VALUE).ok().flatten().and_then(|value| value.number()))
}

fn meaning(value: Option<u32>) -> Receiving {
    match value {
        Some(1) => Receiving::OwnDevices,
        Some(2) => Receiving::Everyone,
        // Without the value nobody has turned it on.
        _ => Receiving::Off,
    }
}

#[cfg(test)]
#[path = "../../tests/unit/network/windows_sharing.rs"]
mod tests;
