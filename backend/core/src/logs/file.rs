//! The log file: rolls over at 10 MB and keeps the newest 5.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

const MAX_BYTES: u64 = 10 * 1024 * 1024;
const KEEP: usize = 5;

pub struct LogFile {
    folder: PathBuf,
    program: String,
    file: Option<File>,
    size: u64,
}

impl LogFile {
    /// Opens `<program>.log` in `folder` for adding, making the folder if needed.
    pub fn open(folder: &Path, program: &str) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        let mut log = Self { folder: folder.to_owned(), program: program.to_owned(), file: None, size: 0 };
        log.reopen()?;
        Ok(log)
    }

    /// Adds text. A write error, such as a full disk, is ignored: logs never stop the app.
    pub fn append(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if self.size + text.len() as u64 > MAX_BYTES {
            self.roll();
        }
        if let Some(file) = &mut self.file
            && file.write_all(text.as_bytes()).is_ok()
        {
            self.size += text.len() as u64;
        }
    }

    fn path(&self, age: usize) -> PathBuf {
        let name = if age == 0 { format!("{}.log", self.program) } else { format!("{}.{age}.log", self.program) };
        self.folder.join(name)
    }

    /// Makes every file one step older. The oldest is replaced.
    fn roll(&mut self) {
        self.file = None;
        for age in (0..KEEP - 1).rev() {
            // A missing file is normal until five exist.
            let _ = fs::rename(self.path(age), self.path(age + 1));
        }
        // On failure `file` stays empty and the app runs without logs.
        let _ = self.reopen();
    }

    fn reopen(&mut self) -> io::Result<()> {
        let file = OpenOptions::new().create(true).append(true).open(self.path(0))?;
        self.size = file.metadata()?.len();
        self.file = Some(file);
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../tests/unit/logs/file.rs"]
mod tests;
