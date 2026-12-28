use std::{sync::mpsc::channel, thread, time::Duration};

use super::*;
use crate::free_folder::free_folder;

#[test]
fn only_a_copy_that_is_alone_cleans_up() {
    let data = free_folder("undofold-present");
    let (first, second) = (Present::default(), Present::default());
    assert_eq!(first.when_alone(&data, || 1), Some(1));
    assert_eq!(first.when_alone(&data, || 1), Some(1), "it does not see itself");
    assert_eq!(second.when_alone(&data, || 2), None);
    assert_eq!(first.when_alone(&data, || 1), None);
    drop(first);
    assert_eq!(second.when_alone(&data, || 2), Some(2));
    drop(second);
    // A power cut leaves the file.
    fs::write(data.join(FOLDER).join("1-1"), "").unwrap();
    assert_eq!(Present::default().when_alone(&data, || 3), Some(3));
    assert_eq!(fs::read_dir(data.join(FOLDER)).unwrap().count(), 1, "only the gate");
}

#[test]
fn a_copy_that_comes_meanwhile_waits() {
    let data = free_folder("undofold-present");
    let (first, second) = (Present::default(), Present::default());
    let (tell, told) = channel();
    thread::scope(|scope| {
        first.when_alone(&data, || {
            scope.spawn(|| tell.send(second.when_alone(&data, || ())).unwrap());
            assert!(told.recv_timeout(Duration::from_millis(200)).is_err());
        });
        assert_eq!(told.recv().unwrap(), None);
    });
}

/// A folder that cannot be used says nothing about others.
#[test]
fn without_an_answer_nobody_is_alone() {
    let data = free_folder("undofold-present");
    fs::write(data.join(FOLDER), "a file").unwrap();
    assert_eq!(Present::default().when_alone(&data, || ()), None);
}
