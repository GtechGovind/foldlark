use super::*;

struct Root(PathBuf);

impl Root {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("foldlark-staging-{name}-{}", process::id()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn is_removed_when_done_or_after_a_crash() {
    let root = Root::new("crash");
    let archives = Archives::new(&root.0.join("data"));
    let staging = archives.staging(&root.0).unwrap();
    let folder = staging.folder.clone();
    fs::write(folder.join("half.txt"), "half").unwrap();
    staging.clear().unwrap();
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
    drop(staging);
    assert!(!folder.exists());

    // Forgetting it is what a crash does.
    let staging = archives.staging(&root.0).unwrap();
    let folder = staging.folder.clone();
    fs::write(folder.join("half.txt"), "half").unwrap();
    std::mem::forget(staging);
    Archives::new(&root.0.join("data")).remove_unfinished();
    assert!(!folder.exists());
    assert_eq!(fs::read_dir(archives.notes()).unwrap().count(), 0);
}

#[test]
fn a_changed_note_removes_nothing_else() {
    let root = Root::new("note");
    let archives = Archives::new(&root.0.join("data"));
    let mine = root.0.join("mine");
    fs::create_dir(&mine).unwrap();
    fs::create_dir_all(archives.notes()).unwrap();
    let bytes: Vec<u8> = mine.as_os_str().encode_wide().flat_map(u16::to_le_bytes).collect();
    fs::write(archives.notes().join("~foldlark-1-1"), &bytes).unwrap();
    fs::write(archives.notes().join("mine"), &bytes).unwrap();
    archives.remove_unfinished();
    assert!(mine.exists());
}
