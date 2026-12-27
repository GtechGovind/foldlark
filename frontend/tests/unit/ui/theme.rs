use super::*;

/// How bright a colour looks, as the web's reading rules define it.
fn brightness(color: Rgba) -> f32 {
    let part = |value: f32| if value <= 0.03928 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) };
    0.2126 * part(color.r) + 0.7152 * part(color.g) + 0.0722 * part(color.b)
}

/// `top` as it looks painted over `below`.
fn over(top: Rgba, below: Rgba) -> Rgba {
    let mix = |top_part: f32, part: f32| top_part * top.a + part * (1. - top.a);
    Rgba { r: mix(top.r, below.r), g: mix(top.g, below.g), b: mix(top.b, below.b), a: 1. }
}

fn contrast(one: Rgba, other: Rgba) -> f32 {
    let (one, other) = (brightness(one), brightness(other));
    (one.max(other) + 0.05) / (one.min(other) + 0.05)
}

#[test]
fn texts_can_be_read_in_both_themes() {
    for (name, colors, mica) in [("dark", dark_colors(), rgb(0x20_2020)), ("light", light_colors(), rgb(0xF3_F3F3))] {
        let (title_bar, sidebar) = solid(settings::Glass::Strong);
        let with_mica = over(Rgba { a: title_bar, ..colors.title_bar }, mica);
        let sidebar = over(Rgba { a: sidebar, ..colors.sidebar }, mica);
        let selected = over(colors.selected, colors.panel);
        for behind in [colors.background, colors.panel, colors.raised, selected, with_mica, sidebar] {
            for text in [colors.text, colors.muted, colors.accent_text, colors.danger] {
                let contrast = contrast(text, behind);
                assert!(contrast >= 4.5, "{name}: {text:?} on {behind:?} has {contrast}");
            }
        }
        assert!(contrast(colors.on_accent, colors.accent) >= 4.5);
    }
}

#[gpui::test]
fn the_theme_follows_the_setting_and_mica_only_shows_in_windows_own_theme(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        allow_mica(true, cx);
        apply(settings::Theme::Automatic, cx);
        // The test window system is light.
        assert!(!colors(cx).dark && colors(cx).title_bar.a < 1.);
        apply(settings::Theme::Dark, cx);
        assert!(colors(cx).dark && colors(cx).title_bar.a == 1.);
        allow_mica(false, cx);
        apply(settings::Theme::Light, cx);
        assert!(!colors(cx).dark && colors(cx).title_bar.a == 1.);
    });
}
