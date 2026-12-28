//! Folders opened in place, and everything below a folder in one list.

use std::{fs, path::PathBuf};

use backend_core::items::SortBy;

use super::{super::tests::TestFolder, *};
use crate::{
    Running,
    archives::Archives,
    files::{Files, FolderEvent, Look, OpenFolder, Rows},
};

fn made() -> TestFolder {
    let folder = TestFolder::new(&["a.txt", "z.txt"]);
    fs::create_dir_all(folder.0.join("dir/inner")).unwrap();
    fs::create_dir(folder.0.join("other")).unwrap();
    for file in ["dir/b.txt", "dir/a.txt", "dir/inner/deep.txt", "other/o.txt"] {
        fs::write(folder.0.join(file), "test").unwrap();
    }
    folder
}

fn open(folder: &TestFolder, look: Look) -> (Running<FolderEvent>, OpenFolder) {
    Files::new(&Archives::new(&folder.0.join("no data"))).open(&Place::Folder(folder.0.clone()), look, None).unwrap()
}

/// Every row with its path from the open folder.
fn paths(rows: &Rows) -> Vec<String> {
    let path = |&item: &usize| rows.below.folder(item).join(&rows.items[item].name).display().to_string();
    rows.visible.iter().map(path).map(|path| path.replace('\\', "/")).collect()
}

/// Waits until the rows are these, and checks each list on the way.
fn until(events: &Running<FolderEvent>, expected: &[&str]) -> Rows {
    let mut last = Vec::new();
    loop {
        match events.next_blocking() {
            Some(FolderEvent::Rows(rows)) => {
                assert!(rows.visible.iter().all(|&item| item < rows.items.len()));
                assert!(rows.places.iter().flatten().flatten().all(|&place| place < rows.items.len()));
                last = paths(&rows);
                if last == expected && !rows.is_loading {
                    return rows;
                }
            }
            other => panic!("{other:?} after {last:?}"),
        }
    }
}

fn opened(folders: &[&str]) -> Look {
    Look { open: folders.iter().map(PathBuf::from).collect(), ..Look::default() }
}

const CLOSED: [&str; 4] = ["dir", "other", "a.txt", "z.txt"];

#[test]
fn a_folder_opens_in_place_and_closes_again() {
    let folder = made();
    let (events, open) = open(&folder, Look::default());
    until(&events, &CLOSED);
    open.look(opened(&["dir"]));
    let one = ["dir", "dir/inner", "dir/a.txt", "dir/b.txt", "other", "a.txt", "z.txt"];
    let rows = until(&events, &one);
    assert_eq!(rows.visible.iter().map(|&item| rows.below.depth(item)).collect::<Vec<_>>(), [0, 1, 1, 1, 0, 0, 0]);
    open.look(opened(&["dir", "dir\\inner"]));
    let two = ["dir", "dir/inner", "dir/inner/deep.txt", "dir/a.txt", "dir/b.txt", "other", "a.txt", "z.txt"];
    until(&events, &two);

    // Changes inside are followed, and what goes takes everything in it along.
    fs::write(folder.0.join("dir/inner/new.txt"), "").unwrap();
    fs::remove_file(folder.0.join("dir/b.txt")).unwrap();
    until(
        &events,
        &["dir", "dir/inner", "dir/inner/deep.txt", "dir/inner/new.txt", "dir/a.txt", "other", "a.txt", "z.txt"],
    );
    fs::rename(folder.0.join("dir/inner"), folder.0.join("dir/renamed")).unwrap();
    let rows = until(&events, &["dir", "dir/renamed", "dir/a.txt", "other", "a.txt", "z.txt"]);
    assert_eq!(*rows.below.open, [PathBuf::from("dir")]);
    open.look(Look::default());
    until(&events, &CLOSED);
}

#[test]
fn groups_filters_and_order_hold_for_what_is_open_in_place() {
    let folder = made();
    let (events, open) = open(&folder, Look { group: Some(SortBy::Type), ..opened(&["dir"]) });
    let rows = until(&events, &["dir", "dir/inner", "dir/a.txt", "dir/b.txt", "other", "a.txt", "z.txt"]);
    assert_eq!(rows.groups.iter().map(|group| group.items).collect::<Vec<_>>(), [5, 2]);
    // What is in a hidden folder is hidden too.
    open.look(Look { filter: "a.txt".into(), ..opened(&["dir"]) });
    until(&events, &["a.txt"]);
}

#[test]
fn everything_below_comes_in_one_list_and_is_followed() {
    let folder = made();
    let (events, open) = open(&folder, Look { is_flat: true, ..Look::default() });
    let all =
        ["dir", "dir/inner", "other", "a.txt", "dir/a.txt", "dir/b.txt", "dir/inner/deep.txt", "other/o.txt", "z.txt"];
    let same = |rows: &Rows| {
        let (mut found, mut all) = (paths(rows), all.map(String::from).to_vec());
        found.sort();
        all.sort();
        found == all && !rows.is_loading
    };
    loop {
        let Some(FolderEvent::Rows(rows)) = events.next_blocking() else { panic!("the folder closed") };
        if same(&rows) {
            break;
        }
    }
    // A new folder is read as well. One that goes takes its items along.
    fs::rename(folder.0.join("dir"), folder.0.join("moved")).unwrap();
    let is_moved = |path: &String| path.starts_with("moved/inner/deep");
    loop {
        let Some(FolderEvent::Rows(rows)) = events.next_blocking() else { panic!("the folder closed") };
        let paths = paths(&rows);
        if paths.iter().any(is_moved) && !paths.iter().any(|path| path.starts_with("dir")) {
            assert_eq!(paths.len(), all.len(), "{paths:?}");
            break;
        }
    }
    open.look(Look::default());
    until(&events, &["moved", "other", "a.txt", "z.txt"]);
}

#[test]
fn a_long_walk_can_be_stopped_and_what_is_here_can_still_be_sorted() {
    let folder = TestFolder::new(&[]);
    for number in 0..400 {
        let inner = folder.0.join(format!("{number:03}"));
        fs::create_dir(&inner).unwrap();
        fs::write(inner.join("file.txt"), "").unwrap();
    }
    let (events, open) = open(&folder, Look { is_flat: true, ..Look::default() });
    open.stop_reading();
    let count = loop {
        match events.next_blocking() {
            Some(FolderEvent::Rows(rows)) if !rows.is_loading => break rows.visible.len(),
            Some(_) => {}
            None => panic!("the folder closed"),
        }
    };
    assert!((400..=800).contains(&count), "{count}");
    let order = backend_core::items::SortOrder { descending: true, ..Default::default() };
    open.look(Look { is_flat: true, order, ..Look::default() });
    loop {
        let Some(FolderEvent::Rows(rows)) = events.next_blocking() else { panic!("the folder closed") };
        if paths(&rows)[0] == "399" {
            assert_eq!(rows.visible.len(), count);
            break;
        }
    }
}

#[test]
fn links_are_not_followed_and_no_path_leads_out() {
    let folder = made();
    let link = folder.0.join("dir").join("loop");
    // Links to folders need a right that not everyone has. Junctions do not.
    let made =
        std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(&folder.0).output().unwrap();
    assert!(made.status.success());
    let (events, open) = open(&folder, Look { is_flat: true, ..Look::default() });
    let rows = loop {
        let Some(FolderEvent::Rows(rows)) = events.next_blocking() else { panic!("the folder closed") };
        if !rows.is_loading {
            break rows;
        }
    };
    assert_eq!(rows.items.len(), 10);
    open.look(opened(&["..", "C:\\Windows", "dir\\..\\.."]));
    until(&events, &CLOSED);
    fs::remove_dir(link).unwrap();
}
