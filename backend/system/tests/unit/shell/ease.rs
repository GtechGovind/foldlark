use std::thread;

use super::*;
use crate::shell::registry::tests::TestHive;

#[test]
fn windows_tells_how_it_looks_and_what_the_user_reads() {
    let ease = Ease::read();
    assert!((100..=225).contains(&ease.text));
    // Also without a contrast theme, Windows has these colours, and they can be told apart.
    let colors = system_colors();
    assert!(colors.window != colors.text && colors.selected != colors.on_selected && colors.window <= 0xFF_FFFF);
    let languages = languages();
    assert!(!languages.is_empty() && languages.iter().all(|name| name.len() >= 2 && name.is_ascii()), "{languages:?}");
}

#[test]
fn watching_ends_when_it_is_told_to() {
    let stop = Signal::new().unwrap();
    thread::scope(|scope| {
        let watching = scope.spawn(|| watch_ease(&stop, &mut |_| {}));
        thread::sleep(Duration::from_millis(50));
        assert!(!watching.is_finished());
        stop.set();
        watching.join().unwrap();
    });
}

#[test]
fn a_changed_value_and_a_new_key_are_heard() {
    let hive = TestHive::new();
    hive.root().create(r"Look\Colors").unwrap();
    let (values, keys) = (hive.root().hear("Look", true).unwrap(), hive.root().hear("Look", false).unwrap());
    let is_set = |heard: &Heard| wait_any(&[heard.handle()], Some(Duration::ZERO)).is_some();
    assert!(!is_set(&values) && !is_set(&keys) && hive.root().hear("Gone", true).is_none());
    let value = crate::shell::registry::Value::text("0 0 0");
    hive.root().write(r"Look\Colors", "Window", Some(&value)).unwrap();
    let limit = Some(Duration::from_secs(20));
    assert!(wait_any(&[values.handle()], limit).is_some());
    assert!(!is_set(&keys), "this one hears only its own key");
    hive.root().create(r"Look\Contrast").unwrap();
    assert!(wait_any(&[keys.handle()], limit).is_some());
}
