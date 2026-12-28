use std::{fs, path::PathBuf, time::Instant};

use super::*;

struct TestFolder(PathBuf);

impl TestFolder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("journal-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn it_names_the_folders_where_something_changed_and_no_others() {
    let folder = TestFolder::new("where");
    fs::create_dir_all(folder.0.join("quiet")).unwrap();
    fs::create_dir_all(folder.0.join("busy\\deep")).unwrap();
    let Some(before) = position(&folder.0) else { return };
    fs::write(folder.0.join("busy\\deep\\file"), "text").unwrap();
    fs::create_dir(folder.0.join("new")).unwrap();
    let started = Instant::now();
    let (folders, after) = changed_since(&folder.0, before, &|| false).unwrap();
    println!("{:?} for {} bytes of the list", started.elapsed(), after.next - before.next);
    assert_eq!(folders.get(Path::new("busy\\deep")), Some(&false));
    assert_eq!(folders.get(Path::new("")), Some(&false));
    assert_eq!(folders.get(Path::new("new")), Some(&true));
    assert!(!folders.contains_key(Path::new("quiet")));
    assert!(after.next > before.next && after.list == before.list);
}

#[test]
fn a_list_that_was_begun_again_or_is_too_short_is_not_trusted() {
    let folder = TestFolder::new("reset");
    let Some(now) = position(&folder.0) else { return };
    assert!(changed_since(&folder.0, Position { list: now.list + 1, ..now }, &|| false).is_none());
    // The first bytes of the list were thrown away long ago, or it holds too much to go through.
    assert!(changed_since(&folder.0, Position { next: 1, ..now }, &|| false).is_none());
    assert!(changed_since(&folder.0, Position { next: now.next - 4096, ..now }, &|| true).is_none());
}

#[test]
fn records_that_make_no_sense_are_refused() {
    assert!(unpack(&[]).is_some_and(|records| records.is_empty()));
    assert!(unpack(&[1; 20]).is_none());
    assert!(unpack(&[0; 80]).is_none());
    let mut longer = [0; 80];
    longer[0] = 81;
    assert!(unpack(&longer).is_none());
    longer[0] = 80;
    assert_eq!(unpack(&longer).map(|records| records.len()), Some(1));
}
