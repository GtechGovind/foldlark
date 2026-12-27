use std::sync::Once;
use windows::Win32::System::Com::CoIncrementMTAUsage;

/// Makes Windows objects usable from every worker thread. Cheap to call again.
pub(crate) fn use_com() {
    static READY: Once = Once::new();
    READY.call_once(|| {
        // SAFETY: no arguments. It is kept for the life of the program, so Windows does not
        // unload and reload its parts between two pictures. If it fails, the next call into
        // Windows returns an error that is handled there.
        let _ = unsafe { CoIncrementMTAUsage() };
    });
}
