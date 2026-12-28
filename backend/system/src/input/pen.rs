//! Tells a pen from a mouse. Windows sends both as a mouse, and marks what came from a pen or a finger.

use windows::Win32::UI::WindowsAndMessaging::GetMessageExtraInfo;

/// The mark of Windows, and the part of it to look at.
const MARK: u32 = 0xFF51_5700;
const MASK: u32 = 0xFFFF_FF00;
/// Set for a finger.
const FINGER: u32 = 0x80;

/// Whether the mouse message that this thread handles right now came from a pen. Answers at once, so unlike the
/// rest here it is for the window's thread.
pub fn is_pen() -> bool {
    // SAFETY: a plain question about this thread.
    let mark = unsafe { GetMessageExtraInfo() }.0 as u32;
    mark & MASK == MARK && mark & FINGER == 0
}

#[cfg(test)]
#[path = "../../tests/unit/input/pen.rs"]
mod tests;
