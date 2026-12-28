use std::{env, fs, process};

use super::*;

const LONG: Duration = Duration::from_secs(60);

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = env::temp_dir().join(format!("script-test-{}-{name}", process::id()));
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    fn file(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, text).unwrap();
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn paths_arrive_as_they_are_and_never_run() {
    let folder = Folder::new("paths");
    let names = [
        "a & echo x > hit.txt & .txt",
        "$(New-Item hit.txt)",
        "`$x; New-Item hit.txt",
        "'; New-Item hit.txt; '",
        "%TEMP%",
        "-Command x",
        "@(1,2)",
        "[a]*(b)",
        "ä €  two  spaces",
        "a, b",
    ];
    // The backslash of a drive stands before the quote.
    let mut items: Vec<_> = names.iter().map(|name| folder.0.join(name)).collect();
    items.push(PathBuf::from(r"C:\"));
    let script =
        folder.file("it's a $script.ps1", "[IO.File]::WriteAllLines(\"$PSScriptRoot\\seen.txt\", [string[]]$args)");
    assert_eq!(run_script(&script, &items, LONG, &|| false), Ok(()));
    let seen = fs::read_to_string(folder.0.join("seen.txt")).unwrap();
    let wanted: Vec<_> = items.iter().map(|item| item.to_str().unwrap()).collect();
    assert_eq!(seen.lines().collect::<Vec<_>>(), wanted);
    assert!(!folder.0.join("hit.txt").exists());
}

#[test]
fn a_script_that_fails_or_never_ends_is_told() {
    let folder = Folder::new("ends");
    let fails = folder.file("fails.ps1", "throw 'x'");
    assert_eq!(run_script(&fails, &[], LONG, &|| false), Err("script_failed"));
    assert_eq!(run_script(&folder.0.join("none.ps1"), &[], LONG, &|| false), Err("script_failed"));
    let endless = folder.file("endless.ps1", "while ($true) { Start-Sleep 1 }");
    assert_eq!(run_script(&endless, &[], Duration::from_millis(300), &|| false), Err("script_too_long"));
    let started = Instant::now();
    assert_eq!(run_script(&endless, &[], LONG, &|| started.elapsed().as_millis() > 300), Err("cancelled"));
    let many = vec![folder.0.join("x".repeat(200)); 200];
    assert_eq!(run_script(&fails, &many, LONG, &|| false), Err("script_too_many"));
}
