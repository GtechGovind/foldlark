use std::{
    fs::{self, File},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use super::*;

const HOLD: &str = "EXPLORER_TEST_HOLD_FILE";

struct Held {
    file: PathBuf,
    child: Child,
}

impl Drop for Held {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(self.file.parent().unwrap());
    }
}

/// A second copy of this test program that has a file open.
fn held(name: &str) -> Held {
    let folder = std::env::temp_dir().join(format!("holders-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir(&folder).unwrap();
    let file = folder.join("busy.txt");
    fs::write(&file, "text").unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap());
    child.args(["--exact", "security::holders::tests::helper_that_holds_a_file", "--ignored"]).env(HOLD, &file);
    let child = child.stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    let held = Held { file, child };
    let started = Instant::now();
    while !held.file.with_file_name("ready").exists() {
        assert!(started.elapsed() < Duration::from_secs(60), "the helper did not start");
        std::thread::sleep(Duration::from_millis(5));
    }
    held
}

#[test]
#[ignore = "started by the tests below"]
fn helper_that_holds_a_file() {
    let file = PathBuf::from(std::env::var_os(HOLD).unwrap());
    let _open = File::open(&file).unwrap();
    fs::write(file.with_file_name("ready"), "").unwrap();
    std::thread::sleep(Duration::from_secs(120));
}

#[test]
fn the_program_that_holds_a_file_is_found_and_can_be_ended() {
    let mut held = held("end");
    let started = Instant::now();
    let found = holders(std::slice::from_ref(&held.file)).unwrap();
    println!("found in {:?}", started.elapsed());
    let [one] = &found[..] else { panic!("{found:?}") };
    assert_eq!(one.id, held.child.id());
    assert!(!one.name.is_empty() && one.can_end && !one.can_close, "{one:?}");
    // Its folder is held by the same program.
    assert_eq!(holders(&[held.file.parent().unwrap().into()]).unwrap(), found);
    // Nothing to ask, because it has no window.
    assert_eq!(close(one), Err(OperationError::NotFound));

    end(one).unwrap();
    assert!(held.child.try_wait().unwrap().is_some());
    assert_eq!(holders(std::slice::from_ref(&held.file)).unwrap(), []);
    assert!(end(one).is_err());
}

#[test]
fn another_program_with_the_same_id_is_never_ended() {
    let mut held = held("other");
    let mut found = holders(std::slice::from_ref(&held.file)).unwrap();
    found[0].started += 1;
    assert_eq!(end(&found[0]), Err(OperationError::NotFound));
    assert_eq!(close(&found[0]), Err(OperationError::NotFound));
    assert!(held.child.try_wait().unwrap().is_none());
}

#[test]
fn windows_itself_and_our_own_app_are_never_ended() {
    let info = |id, kind| RM_PROCESS_INFO {
        Process: RM_UNIQUE_PROCESS { dwProcessId: id, ..Default::default() },
        ApplicationType: kind,
        ..Default::default()
    };
    use windows::Win32::System::RestartManager::{RmCritical, RmExplorer, RmService};
    for kind in [RmCritical, RmExplorer, RmService] {
        let found = holder(&info(1, kind));
        assert!(!found.can_end && !found.can_close, "{kind:?}");
        assert_eq!(end(&found), Err(OperationError::AccessDenied));
    }
    let us = holder(&info(std::process::id(), RmMainWindow));
    assert!(!us.can_end && !us.can_close);
    assert!(holder(&info(1, RmMainWindow)).can_close);
}

#[test]
fn a_free_or_missing_file_has_no_holder() {
    let folder = crate::free_folder::free_folder("free");
    let file = folder.join("a.txt");
    fs::write(&file, "").unwrap();
    assert_eq!(holders(std::slice::from_ref(&file)).unwrap(), []);
    fs::remove_file(&file).unwrap();
    assert_eq!(holders(&[file]).unwrap(), []);
    assert_eq!(holders(&[]).unwrap(), []);
}
