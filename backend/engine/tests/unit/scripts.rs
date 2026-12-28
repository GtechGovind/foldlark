use std::{env, process, thread, time::Instant};

use super::*;

struct Data(PathBuf);

impl Data {
    fn new(name: &str) -> (Self, Scripts) {
        let folder = env::temp_dir().join(format!("scripts-{}-{name}", process::id()));
        fs::create_dir_all(folder.join("scripts")).unwrap();
        let shared = Shared::new(&folder);
        let scripts = Scripts::new(&shared, &Archives::new(&shared.data));
        (Self(folder), scripts)
    }

    fn script(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join("scripts").join(name);
        fs::write(&path, text).unwrap();
        path
    }
}

impl Drop for Data {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn only_scripts_are_listed() {
    let (data, scripts) = Data::new("list");
    data.script("Zip it.ps1", "");
    data.script("Another.PS1", "");
    data.script("notes.txt", "");
    data.script("bad.cmd", "");
    fs::create_dir(data.0.join("scripts").join("folder.ps1")).unwrap();
    let names: Vec<_> = scripts.list().unwrap().next_blocking().unwrap().into_iter().map(|one| one.name).collect();
    assert_eq!(names, ["Another", "Zip it"]);
}

#[test]
fn a_missing_folder_has_no_scripts_and_can_be_made() {
    let (data, scripts) = Data::new("folder");
    fs::remove_dir(data.0.join("scripts")).unwrap();
    assert_eq!(scripts.all(), []);
    let folder = scripts.folder().unwrap().next_blocking().unwrap().unwrap();
    assert!(folder.is_dir());
}

#[test]
fn nothing_outside_of_the_folder_runs() {
    let (data, scripts) = Data::new("outside");
    let outside = data.0.join("outside.ps1");
    fs::write(&outside, "New-Item \"$PSScriptRoot\\ran.txt\"").unwrap();
    let command = data.script("bad.cmd", "echo x > ran.txt");
    let around = data.0.join("scripts").join("..").join("outside.ps1");
    for path in [outside, command, around] {
        assert_eq!(scripts.run(path, Vec::new()).unwrap().next_blocking(), Some("not_found"));
    }
    assert!(!data.0.join("ran.txt").exists());
}

#[test]
fn a_running_script_says_so_and_can_be_stopped() {
    let (data, scripts) = Data::new("stop");
    let path = data.script("Endless.ps1", "while ($true) { Start-Sleep 1 }");
    let job = scripts.run(path.clone(), Vec::new()).unwrap();
    let begun = Instant::now();
    while !scripts.all()[0].is_running {
        assert!(begun.elapsed() < Duration::from_secs(20));
        thread::sleep(Duration::from_millis(20));
    }
    scripts.stop(&path);
    // Stopping is what the user wanted, so there is nothing to tell.
    assert_eq!(job.next_blocking(), None);
    assert!(!scripts.all()[0].is_running);
}

#[test]
fn nothing_in_an_archive_or_on_a_server_is_given_to_a_script() {
    let (data, scripts) = Data::new("closed");
    let script = data.script("a.ps1", "Set-Content \"$PSScriptRoot\\ran.txt\" x");
    let zip = data.0.join("old.zip");
    fs::write(&zip, "not looked into").unwrap();
    assert_eq!(scripts.run_now(&script, &[zip.join("a.txt")]), Err("in_archive"));
    let far = backend_core::navigation::remote_path("Office", "a.txt");
    assert_eq!(scripts.run_now(&script, &[far]), Err("not_local"));
    assert!(!data.0.join("scripts").join("ran.txt").exists());
}
