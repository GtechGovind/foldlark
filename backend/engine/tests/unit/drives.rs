use super::{folders::MOST_FOLDERS, *};

/// A folder of its own under the system temp folder, removed at the end.
struct Folder(PathBuf);

impl Folder {
    fn new(test: &str) -> Self {
        let path = std::env::temp_dir().join(format!("drives-test-{test}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn drives() -> Drives {
    Drives::new(&Archives::new(&std::env::temp_dir().join("no data")))
}

#[test]
fn a_look_tells_folders_files_and_the_nearest_folder_of_what_is_gone() {
    let folder = Folder::new("look");
    let file = folder.0.join("file.txt");
    fs::write(&file, "test").unwrap();
    let gone = folder.0.join(r"gone\deeper");
    let running = drives().look(vec![folder.0.clone(), file, gone, "not a full path".into()]).unwrap();
    let found: Vec<Found> = std::iter::from_fn(|| running.next_blocking()).map(|(_, found)| found).collect();
    let nearest = Some(folder.0.clone());
    assert_eq!(found, [Found::Folder, Found::File, Found::Gone { nearest }, Found::Gone { nearest: None }]);
}

#[test]
fn folders_are_sorted_and_files_left_out() {
    let folder = Folder::new("inside");
    for name in ["b10", "B2", "a"] {
        fs::create_dir(folder.0.join(name)).unwrap();
    }
    fs::write(folder.0.join("file"), "test").unwrap();
    let inside = drives().folders_in(folder.0.clone(), false).unwrap().next_blocking().unwrap().unwrap();
    assert_eq!(inside.folders, ["a", "B2", "b10"].map(|name| folder.0.join(name)));
    assert!(!inside.has_more);
    let gone = drives().folders_in(folder.0.join("gone"), false).unwrap().next_blocking();
    assert_eq!(gone, Some(Err("not_found")));
}

#[test]
fn a_long_list_of_folders_is_cut() {
    let folder = Folder::new("many");
    for number in 0..=MOST_FOLDERS {
        fs::create_dir(folder.0.join(number.to_string())).unwrap();
    }
    let Drives(archives) = drives();
    let inside = first_folders_in(&folder.0, false, &archives, &Cancel::default()).unwrap().unwrap();
    assert_eq!((inside.folders.len(), inside.has_more), (MOST_FOLDERS, true));
    assert_eq!(
        first_folders_in(&folder.0, false, &archives, &{
            let cancel = Cancel::default();
            cancel.stop();
            cancel
        }),
        Ok(None)
    );
}

#[test]
fn a_drive_keeps_its_name_while_it_is_asked_again() {
    let drive = |letter: char, state| Drive { root: format!(r"{letter}:\").into(), kind: DriveKind::Fixed, state };
    let volume = Volume { name: "Work".into(), file_system: "NTFS".into(), space: Space::default() };
    let ready = drive('D', DriveState::Ready(volume));
    let mut drives = vec![ready.clone()];
    merge(&mut drives, Drive { kind: DriveKind::Unknown, ..drive('D', DriveState::Waiting) });
    merge(&mut drives, drive('C', DriveState::Waiting));
    assert_eq!(drives, [drive('C', DriveState::Waiting), ready]);
    merge(&mut drives, drive('D', DriveState::NotAnswering));
    assert_eq!(drives[1].state, DriveState::NotAnswering);
}

#[test]
fn the_drives_of_this_pc_arrive_and_the_watch_ends_when_dropped() {
    let running = drives().watch().unwrap();
    let system = PathBuf::from(format!(r"{}\", std::env::var("SystemDrive").unwrap()));
    loop {
        let drives = running.next_blocking().unwrap();
        if drives.iter().any(|drive| drive.root == system && matches!(drive.state, DriveState::Ready(_))) {
            break;
        }
    }
    let space = drives().space(system).unwrap().next_blocking().unwrap();
    assert!(space.free > 0 && space.free < space.total);
}
