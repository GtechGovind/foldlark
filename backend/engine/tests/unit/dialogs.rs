use super::*;

#[test]
fn a_missing_helper_is_told_once_and_harms_nothing() {
    let data = std::env::temp_dir().join(format!("foldlark-dialogs-unit-{}", std::process::id()));
    let engine = crate::Engine::new(&data);
    let words = DialogWords { button: "Recent".into(), empty: "None".into() };
    // No plugin lies beside a test program.
    let watching = engine.dialogs.follow(words).unwrap();
    assert_eq!(watching.next_blocking(), Some("plugin_missing"));
    assert_eq!(watching.next_blocking(), None);
}
