use super::*;

#[test]
fn home_comes_back_as_it_was_saved() {
    let store = Store::in_memory().unwrap();
    let now = UNIX_EPOCH + Duration::from_secs(2_000_000_000);
    // Not valid text, but Windows allows it.
    let odd: ItemPath = OsString::from_wide(&[0x43, 0x3A, 0x5C, 0xD800]).into();
    let one = |path: &Path, action, time| Use { path: path.into(), kind: ItemKind::File, action, time, app: None };
    let opened = one(&odd, UseAction::Opened, now);
    store.add_use(&one(Path::new(r"C:\old"), UseAction::Opened, now - KEEP_USES - KEEP_USES)).unwrap();
    store.add_use(&opened).unwrap();
    let edited = one(Path::new(r"C:\a.txt"), UseAction::Edited, now);
    let app = (AppUse { id: "App.Id".into(), last_used: Some(now) }, "App".to_owned());
    for _ in 0..2 {
        store.save_windows_uses(std::slice::from_ref(&edited), std::slice::from_ref(&app), now).unwrap();
    }
    let pins = [
        SavedPin { path: odd.clone(), kind: ItemKind::Folder, group: None },
        SavedPin { path: r"C:\a.txt".into(), kind: ItemKind::File, group: Some("Work".into()) },
    ];
    let mut never = NeverSuggest::default();
    for rule in [
        Never::Item(odd.clone()),
        Never::Folder(r"C:\b".into()),
        Never::App("App.Id".into()),
        Never::FileType("pdf".into()),
    ] {
        never.add(rule);
    }
    store.save_home_choices(&pins, &never).unwrap();
    let home = store.home().unwrap();
    assert_eq!((home.history, home.windows_recent, home.apps), (vec![opened], vec![edited], vec![app]));
    assert_eq!((home.pins.as_slice(), home.never), (pins.as_slice(), never));
}

#[test]
fn an_app_start_is_not_lost_while_windows_is_asked() {
    let store = Store::in_memory().unwrap();
    let asked = UNIX_EPOCH + Duration::from_secs(2_000_000_000);
    let (before, after) = (asked - Duration::from_secs(60), asked + Duration::from_secs(1));
    let app = |id: &str, time| (AppUse { id: id.into(), last_used: Some(time) }, id.to_owned());
    store.save_windows_uses(&[], &[app("Known", before), app("Removed", before)], before).unwrap();
    // The names are not known yet at this moment.
    store.add_app_start("Known", "", after).unwrap();
    store.add_app_start("New", "New", after).unwrap();
    // What Windows answers now was collected before the two starts.
    store.save_windows_uses(&[], &[app("Known", before)], asked).unwrap();
    let mut apps = store.home().unwrap().apps;
    apps.sort_by(|a, b| a.0.id.cmp(&b.0.id));
    assert_eq!(apps, [app("Known", after), app("New", after)]);
}
