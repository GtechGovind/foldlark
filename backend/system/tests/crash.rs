//! A crash leaves a report without file names. The crashing program is this test itself, started once more.
#![allow(clippy::unwrap_used)]

use std::{env, fs, path::PathBuf, process::Command};

use backend_system::shell::watch_crashes;

const HOW: &str = "CRASH_HOW";
const WHERE: &str = "CRASH_WHERE";

/// Does nothing unless the test below starts it.
#[test]
fn child() {
    let (Ok(how), Ok(folder)) = (env::var(HOW), env::var(WHERE)) else { return };
    watch_crashes(folder.as_ref(), "9.9.9");
    if how == "panic" {
        let name = String::from("Holiday in Rome.jpg");
        std::thread::Builder::new().spawn(move || panic!("cannot read {name}")).unwrap().join().unwrap_err();
    } else {
        // SAFETY: it is not safe, and that is what the test is about. No memory is ever at this place.
        unsafe { std::ptr::with_exposed_provenance_mut::<u8>(8).write_volatile(1) };
    }
}

fn crash(how: &str) -> String {
    let folder: PathBuf = env::temp_dir().join(format!("foldlark-crash-{how}-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let mut child = Command::new(env::current_exe().unwrap());
    child.args(["--exact", "child", "--test-threads=1"]).env(HOW, how).env(WHERE, &folder).output().unwrap();
    let report = fs::read_to_string(folder.join("crash.new")).unwrap();
    fs::remove_dir_all(&folder).unwrap();
    report
}

#[test]
fn a_panic_and_a_broken_program_leave_a_report() {
    let panic = crash("panic");
    assert!(panic.contains("version: 9.9.9") && panic.contains("crash.rs:") && panic.contains("at: Foldlark+0x"));
    assert!(!panic.contains("Rome") && !panic.contains("jpg"), "{panic}");
    let broken = crash("broken");
    assert!(broken.contains("code: 0xC0000005") && broken.contains("at: Foldlark+0x"), "{broken}");
}
