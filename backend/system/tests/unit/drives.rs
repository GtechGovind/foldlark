//! Checks of story M1-07 for drives. Real drives are only read. Dead ones are pretend.

use super::*;
use std::sync::mpsc;

/// `S` is asleep for a while, `X` is dead, others answer at once.
fn pretend(mut drive: Drive, answers: &mpsc::Sender<Drive>) {
    match drive.root.to_str() {
        Some(r"S:\") => thread::sleep(Duration::from_millis(300)),
        Some(r"X:\") => thread::sleep(Duration::from_secs(3)),
        _ => {}
    }
    drive.state = DriveState::Unavailable(FolderError::DriveGone);
    let _ = answers.send(drive);
}

#[test]
fn slow_and_dead_drives_never_hold_up_the_others() {
    let roots = [r"X:\", r"S:\", r"C:\"].map(PathBuf::from).to_vec();
    let started = Instant::now();
    let mut seen = Vec::new();
    let ended = ask_all(roots, pretend, Duration::from_secs(1), &|| false, &mut |drive| {
        seen.push((drive.root.to_str().unwrap().to_owned(), drive.state, started.elapsed()));
    });
    assert!(ended);
    let order: Vec<_> = seen.iter().map(|(root, state, _)| (root.as_str(), state.clone())).collect();
    let empty = DriveState::Unavailable(FolderError::DriveGone);
    assert_eq!(
        order,
        [
            (r"X:\", DriveState::Waiting),
            (r"S:\", DriveState::Waiting),
            (r"C:\", DriveState::Waiting),
            (r"C:\", empty.clone()),
            (r"S:\", empty),
            (r"X:\", DriveState::NotAnswering),
        ]
    );
    // The order above is the proof. This only says that it did not wait for the time limit of the dead one.
    assert!(seen[3].2 < Duration::from_secs(1), "the healthy drive waited {:?}", seen[3].2);
}

#[test]
fn stopping_does_not_wait_for_a_dead_drive() {
    let started = Instant::now();
    let ended = ask_all(vec![r"X:\".into()], pretend, ANSWER_LIMIT, &|| true, &mut |_| {});
    assert!(!ended);
    assert!(started.elapsed() < Duration::from_millis(200));
}

#[test]
fn the_windows_drive_is_listed_with_its_details() {
    let root = PathBuf::from(std::env::var("SystemDrive").unwrap() + r"\");
    let last = std::cell::RefCell::new(None);
    let ready = || matches!(&*last.borrow(), Some(Drive { state: DriveState::Ready(_), .. }));
    list_drives(&ready, &mut |drive| {
        if drive.root == root {
            *last.borrow_mut() = Some(drive);
        }
    })
    .unwrap();
    let Some(Drive { kind, state: DriveState::Ready(volume), .. }) = last.into_inner() else { panic!("not ready") };
    assert_eq!(kind, DriveKind::Fixed);
    assert!(!volume.file_system.is_empty());
    assert!(volume.space.free > 0 && volume.space.total > volume.space.free);
}

#[test]
fn space_of_a_missing_place_has_a_reason() {
    assert_eq!(space(&std::env::temp_dir().join("no such folder here")), Err(FolderError::NotFound));
}
