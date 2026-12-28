use super::*;

fn entry(label: &str, below: Vec<Entry>) -> Entry {
    let icon = Some(Image { width: 1, height: 1, rgba: vec![0; 4] });
    let choice = Choice::Verb { key: "k".into(), verb: "v".into() };
    Entry { label: label.into(), icon, is_blocked: false, is_checked: false, starts_group: false, below, choice }
}

#[test]
fn more_than_a_menu_can_hold_is_cut_off() {
    let mut left = 5;
    let entries = checked((0..10).map(|_| entry("a", Vec::new())).collect(), 4, &mut left);
    assert_eq!((entries.len(), left), (5, 0));

    let deep = (0..10).fold(entry("last", Vec::new()), |inside, _| entry("list", vec![inside]));
    assert!(checked(vec![deep], 4, &mut 100).is_empty(), "a list without an end has nothing to choose");
}

#[test]
fn names_and_pictures_are_checked() {
    let mut odd = entry(&"ä\n".repeat(1000), Vec::new());
    odd.icon = Some(Image { width: 1000, height: 1000, rgba: vec![0; 4] });
    let clean = checked(vec![odd, entry("\r\n", Vec::new())], 4, &mut 100);
    assert_eq!(clean.len(), 1);
    assert_eq!((clean[0].label.as_str(), &clean[0].icon), ("ä".repeat(200).as_str(), &None));
}

#[test]
fn codes_of_the_plugin_are_only_used_when_they_are_known() {
    let failed = |code: &str| told(&PluginError::Failed(code.into()));
    assert_eq!(failed("cancelled"), None);
    assert_eq!(failed("not_taken"), Some("not_taken"));
    assert_eq!(failed("<script>"), Some("failed"));
    assert_eq!(told(&PluginError::Missing), Some("plugin_missing"));
}
