use super::*;

// Holding real keys would take them from the person at this PC. The tests of backend/system do it with keys
// that no keyboard has.
#[test]
fn off_starts_nothing_and_every_choice_is_different() {
    assert!(follow(SummonKeys::Off).unwrap().is_none());
    let choices =
        [SummonKeys::CtrlShiftSpace, SummonKeys::AltShiftSpace, SummonKeys::WindowsShiftE, SummonKeys::CtrlShiftF12];
    let keys: Vec<_> = choices.into_iter().filter_map(hotkey).collect();
    assert_eq!(keys.len(), choices.len());
    for (at, one) in keys.iter().enumerate() {
        assert!(!keys[..at].contains(one));
        // AltGr is Ctrl and Alt, and types signs in many languages.
        assert!(!(one.ctrl && one.alt), "{one:?}");
    }
}
