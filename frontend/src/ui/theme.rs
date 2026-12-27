//! The colours of the canvas design. Views take colours only from here.
//!
//! The same colours go into the component library, so its boxes and menus match.

use backend_core::{
    logs::{Job, events},
    settings,
};
use gpui::{App, Global, Hsla, Rgba, WindowAppearance, rgb};
use gpui_component::theme::{Theme, ThemeMode};

pub const FONT: &str = "Segoe UI Variable Text";
pub const MONO: &str = "Cascadia Mono";

#[derive(Clone, Copy, Debug)]
pub struct Colors {
    pub background: Rgba,
    /// The title bar. Lets a little of Mica through where Windows draws it.
    pub title_bar: Rgba,
    /// The sidebar. Mica shines through it too, but less.
    pub sidebar: Rgba,
    pub panel: Rgba,
    pub raised: Rgba,
    pub line: Rgba,
    pub text: Rgba,
    pub muted: Rgba,
    /// Folder yellow, the only accent. Put `on_accent` text on it.
    pub accent: Rgba,
    pub on_accent: Rgba,
    /// Accent for text and lines, dark enough in the light theme.
    pub accent_text: Rgba,
    pub selected: Rgba,
    pub danger: Rgba,
    pub document: Rgba,
    pub image: Rgba,
    pub video: Rgba,
    pub code: Rgba,
    pub sheet: Rgba,
    pub pdf: Rgba,
    pub archive: Rgba,
    pub dark: bool,
}

impl Global for Colors {}

/// The colours in use now.
pub fn colors(cx: &App) -> Colors {
    *cx.global::<Colors>()
}

/// Whether Windows can draw Mica behind our windows.
struct Mica(bool);

impl Global for Mica {}

/// Without this call, and with `false`, the title bar has a plain colour.
pub fn allow_mica(allowed: bool, cx: &mut App) {
    cx.set_global(Mica(allowed));
}

/// How much of Mica the user wants to see.
struct Chosen(settings::Glass);

impl Global for Chosen {}

pub fn set_glass(glass: settings::Glass, cx: &mut App) {
    cx.set_global(Chosen(glass));
}

/// How solid the title bar and the sidebar are.
fn solid(glass: settings::Glass) -> (f32, f32) {
    match glass {
        settings::Glass::Off => (1., 1.),
        settings::Glass::Subtle => (0.7, 0.85),
        settings::Glass::Strong => (0.4, 0.55),
    }
}

/// Follows the setting, and Windows when it is automatic. Call it again when either changes.
pub fn apply(theme: settings::Theme, cx: &mut App) {
    let windows_is_dark = matches!(cx.window_appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
    let dark = match theme {
        settings::Theme::Automatic => windows_is_dark,
        settings::Theme::Light => false,
        settings::Theme::Dark => true,
    };
    let changed = cx.try_global::<Colors>().is_some_and(|colors| colors.dark != dark);
    let job = changed.then(|| Job::start(events::THEME_CHANGE));
    let mut colors = if dark { dark_colors() } else { light_colors() };
    // Mica is always in Windows' own theme. Under the other one, texts would be hard to read.
    if dark == windows_is_dark && cx.try_global::<Mica>().is_some_and(|mica| mica.0) {
        let glass = cx.try_global::<Chosen>().map_or_else(settings::Glass::default, |chosen| chosen.0);
        (colors.title_bar.a, colors.sidebar.a) = solid(glass);
    }
    cx.set_global(colors);
    Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);
    Theme::update(cx, |theme| give_to_components(theme, &colors));
    cx.refresh_windows();
    if let Some(job) = job {
        job.done(None);
    }
}

fn dark_colors() -> Colors {
    Colors {
        background: rgb(0x10_1316),
        title_bar: rgb(0x10_1316),
        sidebar: rgb(0x17_1B1F),
        panel: rgb(0x17_1B1F),
        raised: rgb(0x20_262B),
        line: rgb(0x2B_3238),
        text: rgb(0xEC_EFF1),
        muted: rgb(0xA0_ABB4),
        accent: rgb(0xF4_CB45),
        on_accent: rgb(0x1A_1500),
        accent_text: rgb(0xF4_CB45),
        selected: Rgba { a: 0.13, ..rgb(0xF4_CB45) },
        danger: rgb(0xFF_8585),
        document: rgb(0x7F_B0FF),
        image: rgb(0x5C_C8B0),
        video: rgb(0xC9_9BFF),
        code: rgb(0xFF_9F66),
        sheet: rgb(0x85_CF76),
        pdf: rgb(0xFF_8585),
        archive: rgb(0xC2_B08F),
        dark: true,
    }
}

fn light_colors() -> Colors {
    Colors {
        background: rgb(0xF3_F5F6),
        title_bar: rgb(0xF3_F5F6),
        sidebar: rgb(0xFF_FFFF),
        panel: rgb(0xFF_FFFF),
        raised: rgb(0xE6_EAED),
        line: rgb(0xD3_DADF),
        text: rgb(0x14_181B),
        muted: rgb(0x52_5D66),
        accent: rgb(0xF4_CB45),
        on_accent: rgb(0x1A_1500),
        accent_text: rgb(0x76_5800),
        selected: Rgba { a: 0.30, ..rgb(0xF4_CB45) },
        danger: rgb(0xB9_2F2F),
        document: rgb(0x1F_5FC4),
        image: rgb(0x0B_7A64),
        video: rgb(0x7A_3FC0),
        code: rgb(0xB4_500F),
        sheet: rgb(0x2F_7A22),
        pdf: rgb(0xB9_2F2F),
        archive: rgb(0x6F_5D3A),
        dark: false,
    }
}

fn give_to_components(theme: &mut Theme, ours: &Colors) {
    theme.font_family = FONT.into();
    theme.mono_font_family = MONO.into();
    let color = |color: Rgba| Hsla::from(color);
    let to = &mut theme.colors;
    to.background = color(ours.panel);
    to.foreground = color(ours.text);
    to.muted = color(ours.raised);
    to.muted_foreground = color(ours.muted);
    to.border = color(ours.line);
    to.input = color(ours.line);
    to.popover = color(ours.panel);
    to.popover_foreground = color(ours.text);
    to.accent = color(ours.raised);
    to.accent_foreground = color(ours.text);
    to.primary = color(ours.accent);
    to.primary_hover = color(ours.accent);
    to.primary_active = color(ours.accent);
    to.primary_foreground = color(ours.on_accent);
    to.button_primary = color(ours.accent);
    to.button_primary_hover = color(ours.accent);
    to.button_primary_active = color(ours.accent);
    to.button_primary_foreground = color(ours.on_accent);
    to.ring = color(ours.accent_text);
    to.caret = color(ours.accent_text);
    to.selection = color(ours.selected);
    to.title_bar = color(ours.background);
    to.title_bar_border = color(ours.background);
    to.danger = color(ours.danger);
}

#[cfg(test)]
mod tests {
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
        for (name, colors, mica) in [("dark", dark_colors(), rgb(0x20_2020)), ("light", light_colors(), rgb(0xF3_F3F3))]
        {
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
}
