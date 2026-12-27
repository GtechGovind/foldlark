use std::{
    fs, thread,
    time::{Duration, Instant},
};

use super::*;
use crate::Engine;

#[test]
fn pins_and_recent_folders_are_there_once() {
    let folder = std::env::temp_dir().join(format!("taskbar-test-{}", std::process::id()));
    let place = |name: &str| folder.join(name);
    for name in ["pinned", "a", "b", "off"] {
        fs::create_dir_all(place(name)).unwrap();
    }
    let home = Engine::new(&place("data")).home;
    assert_eq!(home.pin(&place("pinned")).unwrap().next_blocking(), None);
    for name in ["a", "pinned", "off", "b", "a"] {
        home.opened(&place(name), true);
        let start = Instant::now();
        // Saved on another thread, with whole seconds. The order within one second does not matter here.
        while !home.recent_folders(9).contains(&place(name)) && name != "pinned" {
            assert!(start.elapsed() < Duration::from_secs(20));
            thread::sleep(Duration::from_millis(5));
        }
    }
    let mut list = JumpList { has_recent: true, without: vec![place("off")], ..JumpList::default() };
    let [pins, mut recent] = groups(&home, &list).map(|group| group.folders);
    recent.sort();
    assert_eq!((pins, recent), (vec![place("pinned")], vec![place("a"), place("b")]));
    list.has_recent = false;
    assert!(groups(&home, &list)[1].folders.is_empty());
    drop(home);
    let _ = fs::remove_dir_all(&folder);
}
