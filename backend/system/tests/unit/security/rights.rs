//! Only on files that the tests made themselves.

use std::fs;

use super::*;
use crate::folders::{For, test_folder::TestFolder};

const ANN: &str = "S-1-5-21-1-2-3-1001";

#[test]
fn rights_come_back_exactly_after_they_were_changed() {
    let test = TestFolder::new();
    fs::create_dir(test.0.join("folder")).unwrap();
    for (path, is_folder) in [(test.file("file"), false), (test.0.join("folder"), true)] {
        let item = Held::open(&path, For::Rights).unwrap();
        let before = rights(&item).unwrap();
        let owner = before.strip_prefix("O:").unwrap().split_once("D:").unwrap().0;
        let changed = given_to(&before, owner, is_folder).unwrap();
        set_rights(&item, &changed).unwrap();
        let now = rights(&item).unwrap();
        // Where the owner could do everything before, that is still the same.
        assert!(now != before || before.contains(&format!("FA;;;{owner})")), "{now}");
        assert!(now.contains("FA;;;"), "{now}");
        // Doing it again adds the entry to one that is there already, and it still comes back.
        set_rights(&item, &before).unwrap();
        assert_eq!(rights(&item).unwrap(), before);
    }
}

#[test]
fn rights_that_were_cut_off_from_the_folder_above_stay_cut_off() {
    let test = TestFolder::new();
    let item = Held::open(&test.file("file"), For::Rights).unwrap();
    let first = rights(&item).unwrap();
    let owner = first.strip_prefix("O:").unwrap().split_once("D:").unwrap().0.to_owned();
    let cut_off = format!("O:{owner}D:PAI(A;;FA;;;{owner})(A;;FR;;;WD)");
    set_rights(&item, &cut_off).unwrap();
    let before = rights(&item).unwrap();
    assert!(before.contains("D:PAI("), "{before}");
    set_rights(&item, &given_to(&before, &owner, false).unwrap()).unwrap();
    set_rights(&item, &before).unwrap();
    assert_eq!(rights(&item).unwrap(), before);
}

#[test]
fn old_rights_are_read_the_same_after_the_folder_above_has_changed() {
    let test = TestFolder::new();
    let folder = test.0.join("folder");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("file"), "text").unwrap();
    let (above, item) =
        (Held::open(&folder, For::Rights).unwrap(), Held::open(&folder.join("file"), For::Rights).unwrap());
    let first = rights(&above).unwrap();
    let owner = first.strip_prefix("O:").unwrap().split_once("D:").unwrap().0.to_owned();
    // Without the mark "AI", as on drives that were set up long ago.
    set_rights(&above, &format!("O:{owner}D:(A;OICI;FA;;;{owner})")).unwrap();
    set_rights(&item, &format!("O:{owner}D:(A;ID;FA;;;{owner})")).unwrap();
    let before = rights(&item).unwrap();
    set_rights(&above, &format!("O:{owner}D:(A;OICI;FA;;;{owner})(A;OICI;FR;;;WD)")).unwrap();
    assert_eq!(rights(&item).unwrap(), before);
}

#[test]
fn the_new_owner_comes_first_and_the_others_stay() {
    let given = |text, is_folder| given_to(text, ANN, is_folder);
    assert_eq!(
        given("O:SYD:PAI(D;;FA;;;WD)(A;ID;FA;;;SY)", true).unwrap(),
        format!("O:{ANN}D:PAI(A;OICI;FA;;;{ANN})(D;;FA;;;WD)(A;ID;FA;;;SY)")
    );
    assert_eq!(given("O:SYD:", false).unwrap(), format!("O:{ANN}D:(A;;FA;;;{ANN})"));
    assert_eq!(given("O:SYD:NO_ACCESS_CONTROL", false).unwrap(), format!("O:{ANN}D:NO_ACCESS_CONTROL"));
    assert_eq!(given("nonsense", false), None);
}

#[test]
fn files_of_windows_are_known_by_their_owner() {
    assert!(belongs_to_installer(&format!("O:{INSTALLER}D:")));
    assert!(!belongs_to_installer(&format!("O:SYD:(A;;FA;;;{INSTALLER})")));
}

#[test]
fn a_folder_that_nobody_may_open_can_still_be_looked_at() {
    let test = TestFolder::new();
    let path = test.0.join("closed");
    fs::create_dir(&path).unwrap();
    fs::write(path.join("in"), "").unwrap();
    let item = Held::open(&path, For::Rights).unwrap();
    let before = rights(&item).unwrap();
    let owner = before.split_once("D:").unwrap().0;
    set_rights(&item, &format!("{owner}D:P(A;;RCWDWO;;;{})", owner.trim_start_matches("O:"))).unwrap();
    let seen = Held::look(&path, true, &|| false);
    set_rights(&item, &before).unwrap();
    let seen = seen.unwrap();
    assert!(seen.is_folder && seen.inside.is_none());
}
