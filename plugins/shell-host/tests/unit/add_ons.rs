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
