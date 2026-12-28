//! The keys that show or hide the app from everywhere.

use std::{io, time::Duration};

use backend_core::settings::SummonKeys;
use backend_system::input::{self, Hotkey, HotkeyError, Summoned};

pub use backend_system::input::Screen;

use crate::Running;

/// Changing the keys back at once may find them still held by the job before.
const TRIES: usize = 5;
const TRY_AGAIN: Duration = Duration::from_millis(100);

/// What the window has to know. Showing and hiding is done here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyNews {
    /// The keys work now.
    Ready,
    /// Another app holds these keys, so they do nothing here. The job has ended.
    Taken,
    /// They were pressed while the app had no window. One should open on this screen.
    OpenOn(Screen),
}

/// Holds the keys until the job is dropped. It sleeps until they are pressed. `None` when they are off.
pub fn follow(keys: SummonKeys) -> io::Result<Option<Running<HotkeyNews>>> {
    let Some(hotkey) = hotkey(keys) else { return Ok(None) };
    Running::start("hotkey", move |events, cancel| {
        let Ok(stop) = cancel.signal() else { return };
        let mut last = 0;
        for left in (0..TRIES).rev() {
            let result = input::follow_hotkey(hotkey, &stop, &mut || _ = events.send(HotkeyNews::Ready), &mut || {
                if let Summoned::NoWindow(screen) = input::show_or_hide(&mut last) {
                    events.send(HotkeyNews::OpenOn(screen));
                }
            });
            match result {
                Err(HotkeyError::Taken) if left > 0 => _ = stop.wait(TRY_AGAIN),
                // Whatever the reason is, other keys may work.
                Err(_) => _ = events.send(HotkeyNews::Taken),
                Ok(()) => {}
            }
            if result != Err(HotkeyError::Taken) || stop.is_set() {
                return;
            }
        }
    })
    .map(Some)
}

fn hotkey(keys: SummonKeys) -> Option<Hotkey> {
    /// The numbers of Windows for these keys.
    const SPACE: u16 = 0x20;
    const F12: u16 = 0x7B;
    let shift = Hotkey { ctrl: false, alt: false, shift: true, windows: false, key: SPACE };
    match keys {
        SummonKeys::Off => None,
        SummonKeys::CtrlShiftSpace => Some(Hotkey { ctrl: true, ..shift }),
        SummonKeys::AltShiftSpace => Some(Hotkey { alt: true, ..shift }),
        SummonKeys::WindowsShiftE => Some(Hotkey { windows: true, key: u16::from(b'E'), ..shift }),
        SummonKeys::CtrlShiftF12 => Some(Hotkey { ctrl: true, key: F12, ..shift }),
    }
}

#[cfg(test)]
#[path = "../tests/unit/hotkey.rs"]
mod tests;
