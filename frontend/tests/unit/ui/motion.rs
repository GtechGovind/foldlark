use std::{fs, path::Path};

use gpui::TestAppContext;

use super::*;

#[gpui::test]
fn nothing_moves_longer_than_the_limit(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        assert_eq!(LONGEST, Duration::from_millis(160));
        for usual in [OPEN, CHANGE, SLIDE, Duration::from_secs(1)] {
            assert!(time(usual, cx) <= LONGEST);
        }
        set(&Settings { motion_speed: 200, ..Settings::default() }, cx);
        assert_eq!(time(OPEN, cx), LONGEST / 2);
        assert_eq!(Theme::global_mut(cx).motion.duration_normal, LONGEST / 2, "dialogs follow the speed too");
    });
}

/// What repeats while something loads has no end. Everything else must come from here, where the limit is kept, and
/// every dialog must use the entrance that follows it.
#[test]
fn no_screen_has_a_movement_of_its_own_length() {
    let mut folders = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
    let mut read = 0;
    while let Some(folder) = folders.pop() {
        for path in fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()) {
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let Ok(code) = fs::read_to_string(&path) else { continue };
            read += 1;
            for line in code.lines().filter(|line| line.contains("Animation::new(")) {
                assert!(line.contains(".repeat()") || path.ends_with("ui/motion.rs"), "{}: {line}", path.display());
            }
            if code.contains(".open_dialog(") {
                assert!(code.contains("sheet(") || code.contains("DialogEntrance::FadeSlide"), "{}", path.display());
            }
        }
    }
    assert!(read > 100, "too few files found, so the check would prove nothing");
}
