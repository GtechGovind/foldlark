//! What every small server needs. The tests of the engine use this too.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering::SeqCst},
};

use backend_core::settings::Server;
use backend_system::security::secrets;

pub const USER: &str = "test";
pub const SECRET: &str = "s\"ecret ü";

/// A folder of its own that goes away at the end.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("foldlark-remote-{}-{}", std::process::id(), NEXT.fetch_add(1, SeqCst));
        let path = std::env::temp_dir().join(name);
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    pub fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }

    pub fn read(&self, name: &str) -> Vec<u8> {
        fs::read(self.0.join(name)).unwrap()
    }

    /// Every path below, with a slash after folders.
    pub fn all(&self) -> Vec<String> {
        fn add(top: &Path, folder: &Path, all: &mut Vec<String>) {
            for item in fs::read_dir(folder).unwrap() {
                let path = item.unwrap().path();
                let name = path.strip_prefix(top).unwrap().to_str().unwrap().replace('\\', "/");
                if path.is_dir() {
                    all.push(name + "/");
                    add(top, &path, all);
                } else {
                    all.push(name);
                }
            }
        }
        let mut all = Vec::new();
        add(&self.0, &self.0, &mut all);
        all.sort();
        all
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// An entry of this test in Windows' store of passwords. It goes away at the end.
pub struct Secret(String);

impl Secret {
    pub fn new(server: &Server, secret: &str) -> Self {
        secrets::save(&server.secret(), secret, false).unwrap();
        Self(server.secret())
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        secrets::forget(&self.0).unwrap();
    }
}

/// For each piece of a slow server.
pub fn slow_down(is_slow: bool) {
    if is_slow {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}
