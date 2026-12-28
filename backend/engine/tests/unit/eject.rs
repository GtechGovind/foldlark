use std::{fs, path::PathBuf};

use super::*;
use crate::operations::Task;

#[test]
fn the_health_comes_after_the_rest() {
    let root = PathBuf::from(std::env::var("SystemDrive").unwrap() + "\\");
    let running = Engine::new(&std::env::temp_dir().join("no data"))
        .drives
        .care(vec![root.clone(), r"\\server\share\".into()])
        .unwrap();
    let first = running.next_blocking().unwrap();
    assert_eq!(first[0].root, root);
    assert!(first.iter().all(|care| care.health.is_none()) && !first[1].can_eject);
    assert_eq!(running.next_blocking().unwrap().len(), 2);
    assert_eq!(running.next_blocking(), None);
}

#[test]
fn it_waits_for_a_copy_to_that_drive_and_for_no_other() {
    let folder = std::env::temp_dir().join(format!("engine-eject-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let engine = Engine::new(&folder);
    let task = |to: &str| Task::Copy { items: vec![PathBuf::from(r"Q:\a")], to: to.into() };
    let using = engine.operations.use_drives(&task(r"R:\Backup"));
    assert!(engine.operations.uses(Path::new(r"r:\")) && engine.operations.uses(Path::new(r"Q:\")));

    let free = engine.eject(r"S:\".into()).unwrap();
    assert_eq!(free.next_blocking(), Some(Ejecting::Failed(EjectError::BuiltIn)));
    let busy = engine.eject(r"R:\".into()).unwrap();
    assert_eq!(busy.next_blocking(), Some(Ejecting::WaitsForWork));
    drop(using);
    assert_eq!(busy.next_blocking(), Some(Ejecting::Failed(EjectError::BuiltIn)));
    assert!(!engine.operations.uses(Path::new(r"R:\")));
    let _ = fs::remove_dir_all(&folder);
}
