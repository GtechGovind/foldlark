use super::*;

#[test]
fn closing_the_window_is_no_failure_and_a_drive_in_use_is_one() {
    let engine = Engine::new(&std::env::temp_dir().join(format!("engine-bitlocker-{}", std::process::id())));
    let root = PathBuf::from(r"Q:\");
    assert_eq!(engine.drives.unlock(root.clone()).unwrap().next_blocking(), Some(Locking::Cancelled));
    assert_eq!(engine.lock_drive(root).unwrap().next_blocking(), Some(Locking::Failed("failed")));
}
