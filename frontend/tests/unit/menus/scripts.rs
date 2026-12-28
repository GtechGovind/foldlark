use std::{fs, time::Instant};

use gpui::{Modifiers, TestAppContext, point, px};

use super::*;
use crate::menus::tests::{Test, folder_with};

#[gpui::test]
fn a_script_gets_the_chosen_files_when_it_is_clicked(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    let file = test.file("some & file.txt");
    let place = file.parent().unwrap().to_owned();
    fs::create_dir(place.join("scripts")).unwrap();
    let text = "[IO.File]::WriteAllText(\"$PSScriptRoot\\..\\seen.log\", $args[0])";
    fs::write(place.join("scripts").join("Zip it.ps1"), text).unwrap();
    test.show(vec![file.clone()], folder_with(1), point(px(40.), px(40.)));
    test.wait("the scripts arrive", |test| test.sees(SCRIPTS).is_some());
    assert!(!place.join("seen.log").exists());
    let row = test.sees(SCRIPTS).unwrap().center();
    test.cx.simulate_click(row, Modifiers::default());
    test.wait("the list opens", |test| test.sees("menus.scripts.folder").is_some());
    // The first of the list.
    test.cx.simulate_keystrokes("right enter");
    let begun = Instant::now();
    while fs::read_to_string(place.join("seen.log")).unwrap_or_default() != file.to_str().unwrap() {
        assert!(begun.elapsed().as_secs() < 60, "the script did not run");
        std::thread::sleep(std::time::Duration::from_millis(20));
        test.cx.run_until_parked();
    }
    assert!(test.asked.borrow().is_empty());
}

#[gpui::test]
fn without_scripts_there_is_no_row(cx: &mut TestAppContext) {
    let mut test = Test::new(cx);
    let file = test.file("a.txt");
    test.show(vec![file], folder_with(1), point(px(40.), px(40.)));
    test.wait("the menu opens", |test| test.sees("menus.open").is_some());
    std::thread::sleep(std::time::Duration::from_millis(100));
    test.cx.run_until_parked();
    assert!(test.sees(SCRIPTS).is_none());
}
