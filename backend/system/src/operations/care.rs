//! How carefully files are copied, and a thread that leaves the PC to others.

use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN, THREAD_MODE_BACKGROUND_END,
};

/// What the user wants from copies, and from moves to another drive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Care {
    /// Each copy is read back from the drive and compared before it gets its name.
    pub verify: bool,
    /// Creation dates, permissions and gaps stay too, as far as the drive can hold them.
    pub exact: bool,
    /// Other programs come first.
    pub quiet: bool,
}

/// While it lives, this thread uses the drive and the processor only when nobody else wants them.
pub(super) struct Quiet(());

impl Quiet {
    pub fn new(is_quiet: bool) -> Option<Self> {
        // SAFETY: this names the thread it runs on, and changes nothing but its priority.
        is_quiet.then(|| unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) }.ok())??;
        is_quiet.then_some(Self(()))
    }
}

impl Drop for Quiet {
    fn drop(&mut self) {
        // SAFETY: as above. It only ends what `new` began.
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_END) };
    }
}
