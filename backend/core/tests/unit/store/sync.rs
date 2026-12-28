use std::time::{Duration, UNIX_EPOCH};

use super::*;

fn folders(volume: u64) -> Folders {
    let of = |path: &str| (path.into(), Some(Identity { volume, number: [7; 16] }));
    Folders { left: of(r"C:\a"), right: (r"E:\b".into(), None) }
}

fn known(path: &str) -> Known {
    let stamp =
        |size, nanos| Stamp { kind: ItemKind::File, size, modified: Some(UNIX_EPOCH + Duration::from_nanos(nanos)) };
    Known { path: path.into(), left: stamp(5, 1_234_567_800), right: stamp(5, 2_000_000_000) }
}

#[test]
fn what_was_the_same_comes_back_for_the_same_folders_only() {
    let store = Store::in_memory().unwrap();
    let (one, two) = (known("one"), known(r"in\two"));
    assert_eq!(store.synced(&folders(1)).unwrap(), []);
    store.save_synced(&folders(1), &[one.clone(), two.clone()]).unwrap();
    assert_eq!(store.synced(&folders(1)).unwrap(), [two, one.clone()], "by path");
    // Another drive came to the same letter.
    assert_eq!(store.synced(&folders(2)).unwrap(), []);
    // Written in another way it is the same place.
    let mut other = folders(1);
    other.left.0 = r"c:\A".into();
    store.save_synced(&other, std::slice::from_ref(&one)).unwrap();
    assert_eq!(store.synced(&folders(1)).unwrap(), [one]);
    store.forget_synced().unwrap();
    assert_eq!(store.synced(&folders(1)).unwrap(), []);
}
