use std::os::windows::fs::OpenOptionsExt;

use super::*;
use crate::test_place::TestPlace;

#[test]
fn files_are_found_again_only_as_they_were_left() {
    let (data, place) = (TestPlace::new("data"), TestPlace::new("kept"));
    let kept = Kept::new(&data);
    let earlier = |name: &str, bytes: &[u8]| Earlier {
        path: place.write(name, bytes),
        bytes: bytes.len() as u64,
        is_whole: !name.contains("part"),
    };
    let tokens = [Some([1; 16]), None, Some([2; 16]), Some([3; 16])];
    assert!(kept.keep(vec![([1; 16], earlier("a.part", b"12")), ([2; 16], earlier("b", b"1"))]));
    // Another start of the program.
    let kept = Kept::new(&data);
    let found = kept.find(&tokens);
    assert_eq!(found[0], Some(Earlier { path: place.join("a.part"), bytes: 2, is_whole: false }));
    assert!(found[1].is_none() && found[2].is_some() && found[3].is_none());
    place.write("a.part", b"123");
    assert!(kept.find(&tokens)[0].is_none());
    kept.forget(&tokens);
    assert!(kept.find(&tokens).iter().all(Option::is_none));
    assert_eq!(place.names(), ["a.part", "b"], "what was changed or is whole belongs to the user");

    // A part that another one takes the place of is of no use, nor is one that is forgotten.
    assert!(
        kept.keep(vec![([1; 16], earlier("c.part", b"12"))]) && kept.keep(vec![([1; 16], earlier("d.part", b"123"))])
    );
    assert_eq!(place.names(), ["a.part", "b", "d.part"]);
    kept.forget(&tokens);
    assert_eq!(place.names(), ["a.part", "b"]);
}

#[test]
fn a_list_that_cannot_be_read_now_is_not_lost() {
    let (data, place) = (TestPlace::new("data"), TestPlace::new("busy"));
    let kept = Kept::new(&data);
    let key = kept.key().unwrap();
    let busy = fs::OpenOptions::new().read(true).share_mode(0).open(data.join("sharing.json")).unwrap();
    let part = Earlier { path: place.write("a.part", b"1"), bytes: 1, is_whole: false };
    assert!(kept.key().is_none() && !kept.keep(vec![([1; 16], part)]));
    assert!(place.names().is_empty(), "nobody would find it again");
    drop(busy);
    assert_eq!(kept.key(), Some(key));
}

#[test]
fn only_our_own_old_parts_are_removed() {
    let (data, place) = (TestPlace::new("data"), TestPlace::new("old"));
    let kept = Kept::new(&data);
    let old = now() - KEPT_FOR.as_secs() - 5;
    let entry = |name: &str, bytes: u64, since| {
        let file = Earlier { path: place.join(name), bytes, is_whole: name.starts_with("whole") };
        Entry { token: name.into(), file, since }
    };
    for name in ["old.part", "changed.part", "whole.part", "new.part", "other.part"] {
        place.write(name, b"1234");
    }
    let files = vec![
        entry("old.part", 4, old),
        entry("changed.part", 3, old),
        entry("whole.part", 4, old),
        entry("new.part", 4, now()),
    ];
    assert!(kept.write(&Saved { files, ..Saved::default() }));
    kept.clean_up();
    assert_eq!(place.names(), ["changed.part", "new.part", "other.part", "whole.part"]);
    assert_eq!(kept.read().unwrap().files.len(), 1);
}

#[test]
fn the_key_stays_and_without_a_place_nothing_does() {
    let data = TestPlace::new("data");
    let key = Kept::new(&data).key().unwrap();
    assert_eq!((key.len(), Kept::new(&data).key()), (32, Some(key)));
    fs::write(data.join("sharing.json"), "{ damaged").unwrap();
    assert!(Kept::new(&data).key().is_some());
    let nowhere = Kept::default();
    assert!(nowhere.key().is_none() && !nowhere.keep(Vec::new()));
}
