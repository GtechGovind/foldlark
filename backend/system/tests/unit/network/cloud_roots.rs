//! Never writes to the registry of the user, so the services are those of this PC, if any.

use super::*;

#[test]
fn every_service_has_a_name_and_a_full_path_once() {
    let roots = cloud_roots();
    let mut folders: Vec<_> = roots.iter().map(|root| root.folder.clone()).collect();
    folders.sort();
    folders.dedup();
    assert_eq!(folders.len(), roots.len());
    assert!(roots.iter().all(|root| !root.name.is_empty() && root.folder.is_absolute()));
}

#[test]
fn a_missing_list_means_no_service() {
    assert!(roots_in(r"Software\Foldlark-no-such-key", CLASSES).is_empty());
    assert_eq!(root(r"Software\Classes\CLSID\{00000000-0000-0000-0000-000000000000}"), None);
}

#[test]
fn watching_tells_at_once_and_ends_when_told() {
    let stop = Signal::new().unwrap();
    let mut told = 0;
    // A PC where nothing ever added a place has no such list.
    if watch_cloud_roots(&stop, &mut |_| {
        told += 1;
        stop.set();
    })
    .is_ok()
    {
        assert_eq!(told, 1);
    }
}
