use super::*;
use std::{cell::Cell, fs, time::Duration};

#[test]
fn too_many_changes_at_once_are_reported_as_overflow() {
    let folder = std::env::temp_dir().join(format!("index-overflow-{}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    let overflow = Cell::new(false);
    watch(&folder, &Signal::new().unwrap(), |heard| {
        match heard {
            Heard::Ready => fs::write(folder.join("first"), "").unwrap(),
            // Nobody listens while these are made, so they do not fit in Windows' own buffer.
            Heard::Changes(_) => {
                (0..3000).for_each(|number| fs::write(folder.join(format!("{number:0>100}")), "").unwrap());
                std::thread::sleep(Duration::from_millis(50));
            }
            Heard::Overflow => overflow.set(true),
        }
        !overflow.get()
    })
    .unwrap();
    fs::remove_dir_all(&folder).unwrap();
    assert!(overflow.get());
}
