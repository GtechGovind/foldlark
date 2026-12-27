use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

use super::*;

struct TestFolder(PathBuf);

impl TestFolder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("system-own-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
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

/// A batch file reads its command line with the most rules of all, so it is the hardest test.
#[test]
fn odd_names_reach_even_a_batch_file_and_run_nothing() {
    let folder = TestFolder::new();
    let script = folder.0.join("own script.cmd");
    fs::write(&script, "@echo off\r\n>\"%~dp0heard.txt\" echo %1\r\n").unwrap();
    for name in ["a & echo hacked> hacked.txt", "x&echo.>hacked.txt", "50% %PATH%", "it's (one) ^ two!"] {
        let _ = fs::remove_file(folder.0.join("heard.txt"));
        match start_program(&script, &[name.into()], &folder.0) {
            Ok(mut child) => {
                child.wait().unwrap();
                let heard = fs::read_to_string(folder.0.join("heard.txt")).unwrap();
                assert_eq!(heard.trim_end().trim_matches('"'), name);
            }
            Err(reason) => assert_eq!(reason, ShellError::UnsafeName),
        }
        assert!(!folder.0.join("hacked.txt").exists(), "{name}");
    }
}

#[test]
fn a_missing_program_is_told() {
    let folder = TestFolder::new();
    let started = start_program(Path::new(r"C:\no-such-folder-7f3a\tool.exe"), &[], &folder.0);
    assert_eq!(started.err(), Some(ShellError::NotFound));
}
