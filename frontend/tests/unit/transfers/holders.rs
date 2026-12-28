//! Files that another app keeps busy: who it is, ending it, and going on when it lets go.

use std::{
    fs,
    os::windows::fs::OpenOptionsExt,
    process::{Child, Command as Program, Stdio},
    time::Instant,
};

use gpui::TestAppContext;

use super::{
    test_place::{Folder, Test},
    *,
};

const HOLD: &str = "EXPLORER_TEST_KEEP_BUSY";

/// Ends the helper also when a test fails.
struct Helper(Child);

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
#[ignore = "started by the test below"]
fn helper_that_keeps_a_file_busy() {
    let file = std::path::PathBuf::from(std::env::var_os(HOLD).unwrap());
    let _open = fs::File::options().read(true).share_mode(0).open(&file).unwrap();
    fs::write(file.with_file_name("ready"), "").unwrap();
    std::thread::sleep(Duration::from_secs(120));
}

#[gpui::test]
fn the_app_that_holds_a_file_is_ended_only_after_a_yes(cx: &mut TestAppContext) {
    let place = Folder::new();
    let from = place.file("from/a.txt", "text");
    let mut program = Program::new(std::env::current_exe().unwrap());
    program.args(["--exact", "transfers::tests_holders::helper_that_keeps_a_file_busy", "--ignored"]);
    let program = program.env(HOLD, &from).stdout(Stdio::null()).stderr(Stdio::null());
    let mut helper = Helper(program.spawn().unwrap());
    let started = Instant::now();
    while !place.0.join("from/ready").exists() {
        assert!(started.elapsed() < Duration::from_secs(60), "the helper did not start");
        std::thread::sleep(Duration::from_millis(5));
    }

    let mut test = Test::new(&place, cx);
    test.start(FileWork::Copy { items: vec![from], to: place.folder("to") });
    test.until("the holder", |view| view.works.first().is_some_and(|work| !work.holders.is_empty()));
    let name = test.view.read_with(test.cx, |view, _| view.works[0].holders[0].name.clone());
    let heard = test.heard();
    assert!(heard.contains(&format!("Open in {name}")) && heard.contains(&format!("End it: {name}")), "{heard}");
    // It has no window that could be asked.
    assert!(!test.shows("transfers-holder-close"));

    test.click("transfers-holder-end");
    assert!(test.heard().contains("What it has not saved is lost."));
    // Enter is no.
    test.press("enter");
    assert!(!test.shows("transfers-yes") && helper.0.try_wait().unwrap().is_none());

    test.click("transfers-when-free");
    assert!(test.heard().contains("Waiting until it is free"));
    test.click("transfers-holder-end");
    test.click("transfers-yes");
    test.until("it goes on by itself", |view| view.works.is_empty());
    assert!(helper.0.try_wait().unwrap().is_some());
    assert_eq!(place.read("to/a.txt"), "text");
}

#[gpui::test]
fn our_own_app_can_not_be_ended(cx: &mut TestAppContext) {
    let place = Folder::new();
    let from = place.file("from/a.txt", "text");
    let busy = fs::File::options().read(true).share_mode(0).open(&from).unwrap();
    let mut test = Test::new(&place, cx);
    test.start(FileWork::Copy { items: vec![from], to: place.folder("to") });
    test.until("the holder", |view| view.works.first().is_some_and(|work| !work.holders.is_empty()));
    assert!(test.shows("transfers-holders") && !test.shows("transfers-holder-end"));
    // Without the button nothing goes on by itself.
    drop(busy);
    test.until("it is free", |view| view.works[0].holders.is_empty());
    assert!(!test.shows("transfers-holders") && test.shows("transfers-retry"));
    assert_eq!(place.read("to/a.txt"), "nothing");
}
