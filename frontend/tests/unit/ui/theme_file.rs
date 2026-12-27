use backend_core::settings::{Settings, Theme};

use super::*;
use crate::ui::theme;

fn ours(cx: &mut App, theme: Theme) -> Colors {
    theme::apply(&Settings { theme, ..Settings::default() }, cx);
    theme::colors(cx)
}

#[gpui::test]
fn a_theme_made_from_ours_looks_the_same_and_shows_each_change(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        let light = ours(cx, Theme::Light);
        let mut file = from_colors("Mine", light);
        assert!(!file.dark && is_readable(&file, light) && file.colors.len() == FIELDS.len());
        cx.set_global(OwnTheme { file: Some(file.clone()), problem: None });
        // The file says light, so the setting does not count.
        let same = ours(cx, Theme::Dark);
        assert_eq!((same.dark, same.text, same.panel), (false, light.text, light.panel));

        file.set("panel", 0x12_3456);
        file.set("text", 0xFF_FFFF);
        cx.set_global(OwnTheme { file: Some(file), problem: None });
        assert_eq!(ours(cx, Theme::Dark).panel, rgb(0x12_3456));
        cx.set_global(OwnTheme::default());
        assert_eq!(ours(cx, Theme::Light).panel, light.panel);
    });
}

#[gpui::test]
fn texts_that_nobody_could_read_are_refused(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        let light = ours(cx, Theme::Light);
        let mut file = ThemeFile::default();
        assert!(is_readable(&file, light));
        file.set("panel", u32::from(light.text) >> 8);
        assert!(!is_readable(&file, light));
    });
}
