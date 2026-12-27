//! Gives memory back to Windows while no window is open.

use windows::Win32::System::{
    Memory::{HeapOptimizeResources, HeapSetInformation},
    SystemServices::{HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION, HEAP_OPTIMIZE_RESOURCES_INFORMATION},
    Threading::{GetCurrentProcess, SetProcessWorkingSetSize},
};

/// Frees what the heap keeps for later, and lets Windows take every page that is not in use.
///
/// Pages come back by themselves when they are needed. So call it once when it gets quiet, not regularly.
pub fn trim_memory() {
    let info =
        HEAP_OPTIMIZE_RESOURCES_INFORMATION { Version: HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION, ..Default::default() };
    // SAFETY: `info` outlives the call and its size is given. No heap means all of them, and the largest
    // number twice is how Windows wants to be asked to empty the working set.
    unsafe {
        // Both only save memory, so a refusal changes nothing.
        let _ = HeapSetInformation(None, HeapOptimizeResources, Some((&raw const info).cast()), size_of_val(&info));
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}
