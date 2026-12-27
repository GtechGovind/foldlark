use std::{fs, path::PathBuf, time::Duration};

use backend_core::settings::Settings;
use backend_engine::Engine;
use gpui::{TestAppContext, rgb};

use super::*;

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The file is read on another thread, so it takes a moment.
fn wait(cx: &mut TestAppContext, is_done: impl Fn(&App) -> bool) {
    for _ in 0..1000 {
        cx.run_until_parked();
        if cx.update(|cx| is_done(cx)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the theme never came");
}

#[gpui::test]
fn a_saved_edit_is_on_the_screen_and_a_mistake_keeps_the_colours(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let folder = Folder(std::env::temp_dir().join(format!("own-theme-{}", std::process::id())));
    let themes = folder.0.join("themes");
    fs::create_dir_all(&themes).unwrap();
    let save = |text: &str| fs::write(themes.join("mine.json"), text).unwrap();
    save(r##"{"name": "Mine", "dark": true, "colors": {"panel": "#102030"}}"##);
    cx.update(|cx| {
        gpui_component::init(cx);
        Backend::install(Engine::new(&folder.0), cx);
        let choose = |new: &mut Settings| new.theme_file = "mine.json".into();
        Backend::engine(cx).settings.try_out(choose);
        super::super::apply_look(cx);
    });
    let problem = |cx: &App| cx.global::<OwnTheme>().problem;
    let panel = |cx: &App| theme::colors(cx).panel;
    wait(cx, |cx| panel(cx) == rgb(0x10_2030));
    save(r##"{"name": "Mine", "dark": true, "colors": {"panel": "#203040"}}"##);
    wait(cx, |cx| panel(cx) == rgb(0x20_3040));
    save(r##"{"name": "Mine", "dark": true, "colors": {"panel": "#20304"}}"##);
    wait(cx, |cx| problem(cx) == Some("settings.own_theme.bad_color"));
    save(r##"{"name": "Mine", "dark": true, "colors": {"panel": "#FFFFFF"}}"##);
    wait(cx, |cx| problem(cx) == Some("settings.own_theme.unreadable"));
    cx.update(|cx| {
        assert_eq!(panel(cx), rgb(0x20_3040), "the last good colours stay");
        follow("", cx);
        show_look(cx);
        assert!(panel(cx) != rgb(0x20_3040) && problem(cx).is_none());
    });
}
