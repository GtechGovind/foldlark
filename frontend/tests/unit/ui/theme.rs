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

const ACCENTS: [Accent; 6] = [Accent::Blue, Accent::Teal, Accent::Green, Accent::Orange, Accent::Red, Accent::Purple];

#[test]
fn texts_can_be_read_in_both_themes_with_every_accent() {
    for (dark, mica) in [(true, rgb(0x20_2020)), (false, rgb(0xF3_F3F3))] {
        for accent in ACCENTS {
            let colors = colors_of(dark, accent, false);
            // Mica is a tint of the theme. Through a low blur anything can shine, also black and white.
            let shines = [
                (Blur::Off, rgb(0x00_0000)),
                (Blur::Off, rgb(0xFF_FFFF)),
                (Blur::Low, rgb(0x00_0000)),
                (Blur::Low, rgb(0xFF_FFFF)),
                (Blur::Medium, mica),
                (Blur::High, mica),
            ];
            let frames = shines.into_iter().flat_map(|(blur, desktop)| {
                (0..=100).step_by(5).map(move |level| over(Rgba { a: solid(blur, level), ..colors.frame }, desktop))
            });
            let sheets = [colors.background, colors.panel, colors.raised, colors.selected];
            assert!(
                sheets.iter().chain(&colors.behind).all(|sheet| sheet.a == 1.),
                "only the frame lets something through"
            );
            for behind in sheets.into_iter().chain(colors.behind).chain(frames) {
                for text in [colors.text, colors.muted, colors.danger] {
                    let contrast = contrast(text, behind);
                    assert!(contrast >= 4.5, "dark {dark}: {text:?} on {behind:?} has {contrast}");
                }
            }
            for behind in sheets {
                let contrast = contrast(colors.accent_text, behind);
                assert!(contrast >= 4.5, "dark {dark}, {accent:?} on {behind:?} has {contrast}");
            }
            assert!(contrast(colors.on_accent, colors.accent) >= 4.5, "{accent:?}");
        }
    }
}

#[gpui::test]
fn the_theme_follows_the_setting_and_mica_only_shows_in_windows_own_theme(cx: &mut gpui::TestAppContext) {
    let with = |theme| Settings { theme, ..Settings::default() };
    cx.update(|cx| {
        gpui_component::init(cx);
        allow_mica(true, cx);
        apply(&with(settings::Theme::Automatic), cx);
        // The test window system is light.
        assert!(!colors(cx).dark && colors(cx).frame.a < 1.);
        apply(&Settings { blur: Blur::Off, ..Settings::default() }, cx);
        assert_eq!(colors(cx).frame.a, 1.);
        apply(&with(settings::Theme::Dark), cx);
        assert!(colors(cx).dark && colors(cx).frame.a == 1.);
        allow_mica(false, cx);
        apply(&with(settings::Theme::Light), cx);
        assert!(!colors(cx).dark && colors(cx).frame.a == 1.);
    });
}

#[gpui::test]
fn a_wild_edit_of_the_file_cannot_make_the_app_unusable(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        let wild = Settings { text_size: 0, row_height: 9999, corners: 9999, see_through: 9999, ..Settings::default() };
        allow_mica(true, cx);
        apply(&wild, cx);
        let sizes = sizes(cx);
        assert_eq!((sizes.text, sizes.row, sizes.corners), (12., 60., 28.));
        assert!(colors(cx).frame.a > 0.39);
    });
}
