//! Test help: a folder that removes itself, and pictures without any library.

use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::Engine;

/// A new folder under the system's temp folder, removed at the end of the test.
pub struct TestFolder(crate::free_folder::FreeFolder);

impl TestFolder {
    pub fn new() -> Self {
        let folder = crate::free_folder::free_folder("engine-media-test");
        Self(folder)
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    pub fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        fs::write(self.path(name), bytes).unwrap();
        self.path(name)
    }

    /// An engine with its own data folder inside this one.
    pub fn engine(&self) -> Engine {
        Engine::new(Path::new(&self.path("data")))
    }
}

/// A picture of one colour, given as blue, green, red.
pub fn bmp(width: u32, height: u32, color: [u8; 3]) -> Vec<u8> {
    let row = (width * 3).next_multiple_of(4);
    let size = row * height;
    let mut file = b"BM".to_vec();
    for number in [54 + size, 0, 54, 40, width, height, 1 | 24 << 16, 0, size, 0, 0, 0, 0] {
        file.extend(number.to_le_bytes());
    }
    let mut line = color.repeat(width as usize);
    line.resize(row as usize, 0);
    file.extend(line.repeat(height as usize));
    file
}
