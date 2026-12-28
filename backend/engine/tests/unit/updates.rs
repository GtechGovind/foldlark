use super::*;
use crate::{Engine, operations::Task};

/// The app's data in a folder of its own.
fn engine(name: &str) -> (PathBuf, Engine) {
    let data = std::env::temp_dir().join(format!("foldlark-updates-unit-{}-{name}", std::process::id()));
    fs::create_dir_all(&data).unwrap();
    (data.clone(), Engine::new(&data))
}

#[test]
fn the_setup_waits_for_work_with_files_and_can_be_stopped() {
    let (data, engine) = engine("waits");
    let copy = engine.operations.join_line();
    let job = engine.updates.install(&engine.operations).unwrap();
    assert_eq!(job.next_blocking(), Some(UpdateNews::WaitsForFiles));
    drop(job);
    // Somebody who stopped waiting holds nobody up.
    let job = engine.updates.install(&engine.operations).unwrap();
    assert_eq!(job.next_blocking(), Some(UpdateNews::WaitsForFiles));
    std::thread::sleep(Duration::from_millis(100));
    drop(copy);
    // Its turn came. There is nothing to install in this test.
    assert_eq!(job.next_blocking(), Some(UpdateNews::Failed("nothing_new")));
    assert_eq!(job.next_blocking(), None);
    // And files can be changed again.
    let made = engine.operations.start(Task::New {
        inside: data.clone(),
        name: "a".into(),
        kind: backend_core::items::ItemKind::Folder,
    });
    let made = made.unwrap();
    while made.next_blocking().is_some() {}
    assert!(data.join("a").is_dir());
    let _ = fs::remove_dir_all(data);
}

#[test]
fn the_app_has_a_version_we_can_compare() {
    let (data, engine) = engine("own");
    assert!(engine.updates.0.own.is_some());
    let _ = fs::remove_dir_all(data);
}
