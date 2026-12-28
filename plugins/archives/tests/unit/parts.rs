use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("undofold-parts-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn with(&self, names: &[&str]) {
        names.iter().for_each(|name| fs::write(self.0.join(name), name).unwrap());
    }

    fn found(&self, name: &str) -> Result<Vec<String>, Code> {
        let name_of = |path: &PathBuf| path.file_name().unwrap().to_str().unwrap().to_owned();
        find(&self.0.join(name)).map(|parts| parts.iter().map(name_of).collect())
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn finds_the_parts_of_every_kind() {
    let folder = Folder::new();
    folder.with(&["a.zip", "b.7z.001", "b.7z.002", "c.part01.rar", "c.part02.rar", "d.rar", "d.r00", "d.r01"]);
    assert_eq!(folder.found("a.zip").unwrap(), ["a.zip"]);
    assert_eq!(folder.found("b.7z.001").unwrap(), ["b.7z.001", "b.7z.002"]);
    assert_eq!(folder.found("c.part02.rar").unwrap(), ["c.part01.rar", "c.part02.rar"]);
    assert_eq!(folder.found("d.rar").unwrap(), ["d.rar", "d.r00", "d.r01"]);
}

#[test]
fn notices_a_missing_part() {
    let folder = Folder::new();
    folder.with(&["a.zip.001", "a.zip.003", "b.part2.rar"]);
    assert_eq!(folder.found("a.zip.001"), Err(PART_MISSING));
    assert_eq!(folder.found("b.part2.rar"), Err(PART_MISSING));
}

#[test]
fn reads_and_writes_across_parts() {
    let folder = Folder::new();
    let path = folder.0.join("x.zip");
    let mut output = Output::new(&path, Some(4)).unwrap();
    output.write_all(b"0123456789").unwrap();
    output.finish().unwrap();
    assert_eq!(fs::read(folder.0.join("x.zip.003")).unwrap(), b"89");

    let mut parts = Parts::open(&folder.0.join("x.zip.001")).unwrap();
    let mut all = String::new();
    parts.read_to_string(&mut all).unwrap();
    assert_eq!((all.as_str(), parts.size(), parts.count()), ("0123456789", 10, 3));
    parts.seek(SeekFrom::End(-3)).unwrap();
    all.clear();
    parts.read_to_string(&mut all).unwrap();
    assert_eq!(all, "789");
    // Nothing that is there is ever written over.
    assert!(Output::new(&path, Some(4)).is_err());
}
