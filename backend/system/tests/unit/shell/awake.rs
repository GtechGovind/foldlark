use windows::Win32::System::Power::EXECUTION_STATE;

use super::*;

/// What this thread asks for now. Setting the same again gives the old answer.
fn asked() -> EXECUTION_STATE {
    // SAFETY: a plain call that only changes this thread.
    unsafe {
        let before = SetThreadExecutionState(ES_CONTINUOUS);
        SetThreadExecutionState(before | ES_CONTINUOUS);
        before
    }
}

#[test]
fn the_pc_stays_awake_only_as_long_as_the_guard_lives() {
    let needs_system = || asked().contains(ES_SYSTEM_REQUIRED);
    assert!(!needs_system());
    let awake = Awake::new();
    assert!(needs_system());
    // Another thread, and with it another job, has its own say.
    assert!(!std::thread::spawn(move || asked().contains(ES_SYSTEM_REQUIRED)).join().unwrap());
    drop(awake);
    assert!(!needs_system());
}
