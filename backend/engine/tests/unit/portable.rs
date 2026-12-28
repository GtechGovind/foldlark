use super::*;

/// A folder of its own under the system temp folder, removed at the end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("portable-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn only_a_folder_beside_the_program_turns_it_on() {
    let folder = Folder::new("beside");
    let program = folder.0.join("Foldlark.exe");
    assert_eq!(folder_beside(&program), None);
    fs::write(folder.0.join(FOLDER), "a file").unwrap();
    assert_eq!(folder_beside(&program), None);
    fs::remove_file(folder.0.join(FOLDER)).unwrap();
    fs::create_dir(folder.0.join(FOLDER)).unwrap();
    assert_eq!(folder_beside(&program), Some(folder.0.join(FOLDER)));
}

#[test]
fn a_folder_that_can_be_written_to_is_used_itself() {
    let folder = Folder::new("writable");
    assert!(ReadOnlyCopy::when_needed(&folder.0, &folder.0).unwrap().is_none());
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
}

#[test]
fn a_read_only_folder_is_copied_and_the_copy_goes_away() {
    let folder = Folder::new("read-only");
    let (data, temp) = (folder.0.join("data"), folder.0.join("temp"));
    fs::create_dir_all(&data).unwrap();
    fs::create_dir(&temp).unwrap();
    fs::write(data.join("settings.json"), "{}").unwrap();
    // A folder of this name makes the test file impossible, as a locked stick does.
    fs::create_dir(data.join("write.test")).unwrap();
    // One left behind, and a folder of somebody else.
    let (old, other) = (temp.join(format!("{COPY}1")), temp.join(format!("{COPY}of mine")));
    for folder in [&old, &other] {
        fs::create_dir(folder).unwrap();
    }
    fs::write(old.join(IN_USE), "").unwrap();

    let copy = ReadOnlyCopy::when_needed(&data, &temp).unwrap().unwrap();
    assert_eq!(fs::read_to_string(copy.data.join("settings.json")).unwrap(), "{}");
    assert!(!old.exists() && other.exists());
    // While it is in use, another start leaves it alone.
    remove_old(&temp);
    assert!(copy.data.join("settings.json").exists());
    let place = copy.data.clone();
    drop(copy);
    assert!(!place.exists());
    assert_eq!(fs::read_to_string(data.join("settings.json")).unwrap(), "{}");
}
