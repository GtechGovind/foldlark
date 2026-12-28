//! A real message would appear on the user's screen, so only its parts are tested.

use super::*;

#[test]
fn a_text_that_is_too_long_ends_between_two_letters() {
    let read = |place: &[u16]| String::from_utf16(place.split(|unit| *unit == 0).next().unwrap()).unwrap();
    let mut place = [0; 6];
    fill(&mut place, "short");
    assert_eq!(read(&place), "short");
    // The picture takes two units, and the zero at the end needs room too.
    let mut place = [0; 6];
    fill(&mut place, "four\u{1F4C1}");
    assert_eq!(read(&place), "four");
}

#[test]
fn a_click_and_a_closed_message_end_the_wait() {
    let told = |message, value: u32| {
        let mut heard_quit = MSG::default();
        // SAFETY: no window is touched, and the message is read by the thread that sent it.
        unsafe {
            heard(HWND::default(), message, WPARAM(0), LPARAM(value as isize));
            let _ = GetMessageW(&mut heard_quit, None, 0, 0);
        }
        heard_quit.wParam.0
    };
    assert_eq!(told(HEARD, NIN_BALLOONUSERCLICK), 1);
    assert_eq!(told(HEARD, NIN_BALLOONTIMEOUT), 0);
    assert_eq!(told(WM_TIMER, 1), 0);
}
