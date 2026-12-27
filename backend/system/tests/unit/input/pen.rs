use windows::Win32::{Foundation::LPARAM, UI::WindowsAndMessaging::SetMessageExtraInfo};

use super::*;

#[test]
fn a_pen_is_neither_a_mouse_nor_a_finger() {
    let says = |mark: u32| {
        // SAFETY: only a number of this thread.
        unsafe { SetMessageExtraInfo(LPARAM(mark as isize)) };
        is_pen()
    };
    assert!(!says(0));
    assert!(says(0xFF51_5700) && says(0xFF51_5703));
    assert!(!says(0xFF51_5780) && !says(0xFF51_5781));
    assert!(!says(0x1234_5678));
}
