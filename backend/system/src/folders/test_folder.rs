//! A folder of its own for each test, removed afterwards.

use super::long_path;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

static NEXT: AtomicU32 = AtomicU32::new(0);

/// The path is in the long form, so tests can make names Windows normally refuses.
pub struct TestFolder(pub PathBuf);

impl TestFolder {
    pub fn new() -> Self {
        let name = format!("folders-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = long_path(&std::env::temp_dir().join(name)).unwrap();
        // Fails if it exists, so a test never works in, or removes, a folder it did not make.
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    /// Makes a small file and returns its path.
    pub fn file(&self, name: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, "test").unwrap();
        path
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        // Some tests remove or rename the folder themselves.
        let _ = fs::remove_dir_all(&self.0);
    }
}
