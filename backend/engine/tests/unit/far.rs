use super::*;
use backend_core::items::ItemKind;
use std::sync::atomic::{AtomicBool, Ordering};

fn items(count: usize) -> Arc<Vec<Item>> {
    let item = Item {
        name: "a".into(),
        kind: ItemKind::File,
        size: 0,
        modified: None,
        hidden: false,
        system: false,
        cloud_only: false,
    };
    Arc::new(vec![item; count])
}

#[test]
fn only_the_newest_lists_are_kept() {
    let far = Far::default();
    for at in 0..40 {
        far.remember(Path::new(&format!(r"\\server\share\{at}")), &items(1));
    }
    assert!(far.last_list(Path::new(r"\\server\share\7")).is_none());
    // Windows takes large and small letters as the same.
    assert!(far.last_list(Path::new(r"\\SERVER\share\39")).is_some());
    far.remember(Path::new(r"\\server\share\large"), &items(MOST_ITEMS + 1));
    assert!(far.last_list(Path::new(r"\\server\share\39")).is_none());
    assert!(far.last_list(Path::new(r"\\server\share\large")).is_some());
    far.forget(Path::new(r"\\server\share"));
    assert!(far.last_list(Path::new(r"\\server\share\large")).is_none());
}

#[test]
fn folders_on_a_drive_are_let_go_and_look_again_afterwards() {
    let (far, stop, other, looked) =
        (Far::default(), Cancel::default(), Cancel::default(), Arc::new(AtomicBool::new(false)));
    let looks = looked.clone();
    let alive = far.watches(Path::new(r"Z:\a"), &stop, move || looks.store(true, Ordering::Relaxed));
    let _other = far.watches(Path::new(r"Y:\a"), &other, || {});
    let watch = stop.clone();
    let thread = thread::spawn(move || {
        while !watch.is_stopped() {
            thread::sleep(Duration::from_millis(1));
        }
        drop(alive);
    });
    let let_go = far.let_go(Path::new(r"z:\"));
    assert!(thread.is_finished() || thread.join().is_ok());
    assert!(!other.is_stopped());
    assert!(!looked.load(Ordering::Relaxed));
    drop(let_go);
    assert!(looked.load(Ordering::Relaxed));
}

#[test]
fn a_question_to_a_silent_pc_ends() {
    assert_eq!(within(Duration::from_secs(20), || 1), Some(1));
    let started = Instant::now();
    assert_eq!(within(Duration::from_millis(50), || thread::sleep(Duration::from_secs(5))), None);
    assert!(started.elapsed() < Duration::from_secs(4));
}
