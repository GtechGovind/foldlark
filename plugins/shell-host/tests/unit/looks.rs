use super::*;
use crate::{test_files::Temp, threads::wait_for};

fn of(name: &str) -> Look {
    let folder = Temp::new();
    let file = LookAt { path: folder.file(name), icon: true, inside: true };
    wait_for(move || Ok(look(&file, 64))).unwrap()
}

#[test]
fn a_plain_file_has_nothing_of_its_own() {
    let look = of("a.no-such-kind-7f3a");
    assert!(look.icon.is_none() && look.inside.is_none() && look.badges.is_empty());
}

#[test]
fn a_shortcut_is_a_link_with_the_icon_of_what_it_opens() {
    let look = of("a.url");
    assert!(look.icon.is_some_and(|icon| icon.is_whole(64)));
    assert_eq!(look.badges, [Badge::Link]);
}

#[test]
fn a_file_that_is_gone_has_no_look() {
    let file = LookAt { path: r"C:\no-such-folder-7f3a\a.url".into(), icon: true, inside: true };
    let look = wait_for(move || Ok(look(&file, 64))).unwrap();
    assert!(look.icon.is_none() && look.badges.is_empty());
}
