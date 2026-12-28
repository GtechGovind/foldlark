use super::*;

#[test]
fn the_list_follows_the_settings() {
    let mut settings = Settings::default();
    keep_off(&mut settings, &[r"C:\a".into(), r"C:\a".into()]);
    assert_eq!(settings.not_on_taskbar, [r"C:\a"]);
    let list = list_for(&settings);
    assert!(list.has_recent && list.without == [PathBuf::from(r"C:\a")]);
    assert_ne!((list.pinned.as_str(), list.recent.as_str()), ("window.taskbar.pinned", "window.taskbar.recent"));
    settings.home_recent = false;
    assert!(!list_for(&settings).has_recent);
}
