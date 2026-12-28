use std::{
    fs,
    io::Write,
    sync::atomic::{AtomicU32, Ordering},
    time::Instant,
};

use super::*;

struct TestFolder(std::path::PathBuf);

impl TestFolder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("system-hash-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn all_three_give_the_published_values() {
    let folder = TestFolder::new();
    let path = folder.0.join("abc.txt");
    fs::write(&path, "abc").unwrap();
    let known = [
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85",
        "900150983cd24fb0d6963f7d28e17f72",
    ];
    assert_eq!(hash_file(&path, &HashKind::ALL, &mut |_| true).unwrap(), known);
    fs::write(&path, "").unwrap();
    let empty = hash_file(&path, &[HashKind::Md5], &mut |_| true).unwrap();
    assert_eq!(empty, ["d41d8cd98f00b204e9800998ecf8427e"]);

    let sha256 = |path: &Path| hash_file(path, &[HashKind::Sha256], &mut |_| true);
    let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    assert_eq!(sha256(&path).unwrap(), [empty]);
    fs::write(&path, vec![b'a'; 1_000_000]).unwrap();
    let million = "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0";
    assert_eq!(sha256(&path).unwrap(), [million]);
    assert_eq!(sha256(&folder.0.join("gone")), Err(HashError::File(MediaError::NotFound)));
}

#[test]
fn a_file_that_changes_never_gets_a_checksum() {
    let folder = TestFolder::new();
    let path = folder.0.join("big.bin");
    let hash = |read: &mut dyn FnMut(u64) -> bool| hash_file(&path, &[HashKind::Blake3], read);
    fs::write(&path, vec![1; 3 * PORTION]).unwrap();

    // Written to in the middle, with the same size.
    let mut portions = 0;
    let changed = hash(&mut |_| {
        portions += 1;
        if portions == 2 {
            fs::write(&path, vec![2; 3 * PORTION]).unwrap();
        }
        true
    });
    assert_eq!(changed, Err(HashError::Changed));

    // Replaced by another file, as programs do when they save.
    let other = folder.0.join("other.bin");
    fs::write(&other, vec![1; 3 * PORTION]).unwrap();
    let replaced = hash(&mut |_| {
        let _ = fs::rename(&other, &path);
        true
    });
    assert_eq!(replaced, Err(HashError::Changed));

    let mut writer = OpenOptions::new().append(true).open(&path).unwrap();
    writer.write_all(b"more").unwrap();
    assert_eq!(hash(&mut |_| true), Err(HashError::BeingWritten));
    drop(writer);
    assert!(hash(&mut |_| true).is_ok());
    assert_eq!(hash(&mut |_| false), Err(HashError::File(MediaError::Stopped)));
}

#[test]
#[ignore = "measures the speed: run it alone with --release"]
fn speed() {
    let folder = TestFolder::new();
    let path = folder.0.join("big.bin");
    fs::write(&path, vec![7; 256 * PORTION]).unwrap();
    for kind in HashKind::ALL {
        let started = Instant::now();
        hash_file(&path, &[kind], &mut |_| true).unwrap();
        println!("{kind:?}: {:.0} MB/s", 256. / started.elapsed().as_secs_f64());
    }
}
