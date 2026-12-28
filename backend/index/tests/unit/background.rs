use windows::Win32::System::Threading::{GetThreadPriority, THREAD_PRIORITY};

use super::*;

#[test]
fn reading_drives_leaves_at_least_half_of_the_processor_and_goes_last() {
    let workers = Workers::default();
    let pool = workers.get().unwrap();
    let all = thread::available_parallelism().unwrap().get();
    assert!(pool.current_num_threads() <= (all / 2).max(1), "{} of {all}", pool.current_num_threads());
    // All drives share them, so more drives do not take more.
    assert!(Arc::ptr_eq(&pool, &workers.get().unwrap()));
    // SAFETY: asks about the thread that runs this.
    let priorities = pool.broadcast(|_| THREAD_PRIORITY(unsafe { GetThreadPriority(GetCurrentThread()) }));
    // SAFETY: as above.
    let usual = unsafe { GetThreadPriority(GetCurrentThread()) };
    assert!(priorities.iter().all(|one| one.0 < usual), "{priorities:?}");
    drop(pool);
    assert!(workers.is_idle(), "nothing stays when no drive is read");
}
