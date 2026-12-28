use super::*;

#[test]
fn a_class_is_read_as_the_registry_writes_it() {
    let text = "{09799AFB-AD67-11D1-ABCD-00C04FC30936}";
    let class = parse(text).unwrap();
    assert_eq!(class, NOT_NEEDED[0]);
    assert_eq!(braces(&class), text);
    for wrong in ["", "{}", "7-Zip", "09799AFB-AD67-11D1-ABCD-00C04FC30936", "{+9799AFB-AD67-11D1-ABCD-00C04FC30936}"] {
        assert_eq!(parse(wrong), None, "{wrong}");
    }
}

#[test]
fn what_the_app_has_itself_is_left_out() {
    let found = find(&["*", "Directory", "Folder", "AllFilesystemObjects"].map(String::from), 1, false, None);
    let ids: Vec<_> = found.iter().map(|found| found.add_on.id.clone()).collect();
    assert!(NOT_NEEDED.iter().all(|class| !ids.contains(&braces(class))));
    assert!(ids.iter().all(|id| id != "verb:open"));
    let mut once = ids.clone();
    once.sort();
    once.dedup();
    assert_eq!(once.len(), ids.len(), "an add-on is listed twice");
}

/// The app cannot do these itself, so they come from Windows, and only where it offers them.
#[test]
fn what_only_windows_can_do_is_asked_for() {
    let ids = |kinds: &[&str]| -> Vec<_> {
        let kinds: Vec<_> = kinds.iter().map(|kind| kind.to_string()).collect();
        find(&kinds, 1, false, None).into_iter().map(|found| found.add_on.id).collect()
    };
    // Rotating a picture, casting, and pinning to Start and the taskbar.
    let pictures = ids(&[r"SystemFileAssociations\.jpg", r"SystemFileAssociations\image"]);
    assert!(pictures.contains(&"{FFE2A43C-56B9-4BF5-9A79-CC6D4285608A}".into()), "{pictures:?}");
    assert!(pictures.contains(&"{7AD84985-87B4-4A16-BE58-8B72A5B390F7}".into()), "{pictures:?}");
    let programs = ids(&["exefile", "*"]);
    assert!(programs.contains(&"{90AA3A4E-1CBA-4233-B8BB-535773D48449}".into()), "{programs:?}");
}
