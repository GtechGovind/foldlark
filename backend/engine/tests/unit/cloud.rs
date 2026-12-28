use super::*;

/// With files of a service, the package of Windows features tests the same calls.
#[test]
fn a_folder_without_a_service_has_no_states_and_takes_no_wishes() {
    let folder = std::env::temp_dir().join(format!("engine-cloud-{}", std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("a.txt"), "a").unwrap();
    let running = Cloud.states(folder.clone(), vec!["a.txt".into()]).unwrap();
    assert!(running.next_blocking().is_none());
    let running = Cloud.keep(vec![folder.join("a.txt"), folder.join("gone.txt")], Keep::Online).unwrap();
    assert_eq!(running.next_blocking(), Some(Kept { done: 0, failed: 2 }));
    // Nothing here is online only, so nobody is asked.
    assert!(Cloud.guard(vec![folder.clone()]).unwrap().next_blocking().is_none());
    std::fs::remove_dir_all(&folder).unwrap();
}
