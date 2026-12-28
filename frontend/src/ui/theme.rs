//! The colours, sizes and shadows of the design. Views take them only from here.
//!
//! The same colours go into the component library, so its boxes and menus match.

use backend_core::{
    logs::{Job, events},
    settings::{self, Accent, Blur, Settings},
};
use backend_engine::ease::Ease;
use gpui::{App, BoxShadow, Global, Hsla, Pixels, Rgba, WindowAppearance, point, px, rgb, rgba};
use gpui_component::theme::{Theme, ThemeMode};

use super::{theme_contrast, theme_file, touch};

/// The largest text in the lists, and how much larger the texts of a fixed size get. More has no room in the window.
const MOST_TEXT: f32 = 28.;
const MOST_LARGER: f32 = 1.5;
/// The text size for which all others are made.
const USUAL_TEXT: f32 = 14.;
/// The height of a row beside its text.
const ROW: f32 = 1.9;

/// Dark and light of a QR code. Cameras need them like this, also in the dark theme.
pub const QR: [u32; 2] = [0x000000, 0xffffff];
pub const FONT: &str = "Segoe UI Variable Text";
pub const MONO: &str = "Cascadia Mono";

#[derive(Clone, Copy, Debug)]
pub struct Colors {
    /// Around the sheets: title bar and sidebar. Lets a little of the desktop through where Windows draws it.
    pub frame: Rgba,
    /// The two sheets behind the open folder, the farther one first.
    pub behind: [Rgba; 2],
    /// An area set into a sheet, such as the details panel.
    pub background: Rgba,
    /// The sheet with the content.
    pub panel: Rgba,
    /// Under the pointer, and quiet buttons.
    pub raised: Rgba,
    pub line: Rgba,
    pub text: Rgba,
    pub muted: Rgba,
    /// Main buttons and progress. Put `on_accent` text on it.
    pub accent: Rgba,
    pub on_accent: Rgba,
    /// Accent for text and lines.
    pub accent_text: Rgba,
    pub selected: Rgba,
    pub danger: Rgba,
    pub success: Rgba,
    pub folder_back: Rgba,
    pub folder_front: Rgba,
    pub page: Rgba,
    pub page_edge: Rgba,
    /// Over what is selected, found, and found and looked at, on a page. They let the letters through.
    pub marked: Rgba,
    pub found: Rgba,
    pub found_now: Rgba,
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

/// The sizes the user can change, in pixels.
#[derive(Clone, Copy, Debug)]
pub struct Sizes {
    pub text: f32,
    pub row: f32,
    /// How round a sheet is. Smaller things are rounder in proportion.
    pub corners: f32,
    /// How wide the sidebar is.
    pub sidebar: f32,
    /// How much larger than usual the texts are, as set here and in Windows.
    letters: f32,
    /// From 0 to 1.
    shadow: f32,
    has_edges: bool,
}

impl Global for Sizes {}

/// The sizes in use now.
pub fn sizes(cx: &App) -> Sizes {
    *cx.global::<Sizes>()
}

/// A size of a text, or of what must grow with it, at the usual text size. It follows what the user has set.
pub fn letters(size: f32, cx: &App) -> Pixels {
    px(size * sizes(cx).letters)
}

/// Under a sheet, or with `high` under something that lies above everything.
pub fn shadow(high: bool, cx: &App) -> Vec<BoxShadow> {
    let (down, blur, solid) = if high { (24., 30., 0.52) } else { (10., 15., 0.28) };
    shade(down, blur, solid, solid * 1.8, cx)
}

/// Under a note or a few lines that lie above a sheet. The shadow of a sheet would be larger than they are.
pub fn small_shadow(cx: &App) -> Vec<BoxShadow> {
    shade(4., 12., 0.4, 0.8, cx)
}

/// Under a small thing that lies on a sheet, such as the chosen one of a few values.
pub fn low_shadow(cx: &App) -> Vec<BoxShadow> {
    shade(1., 3., 0.36, 0.8, cx)
}

/// `light` and `dark` are how solid it is in a light and in a dark theme at full strength.
fn shade(down: f32, blur: f32, light: f32, dark: f32, cx: &App) -> Vec<BoxShadow> {
    if sizes(cx).has_edges {
        // In a contrast theme a line stands for the shadow.
        let (offset, blur_radius, spread_radius) = (point(px(0.), px(0.)), px(0.), px(1.5));
        return vec![BoxShadow { color: colors(cx).text.into(), offset, blur_radius, spread_radius, inset: false }];
    }
    let strength = sizes(cx).shadow;
    if strength == 0. {
        return Vec::new();
    }
    let (color, solid) = if colors(cx).dark { (rgb(0x00_0000), dark) } else { (rgb(0x18_3050), light) };
    vec![BoxShadow {
        color: Hsla::from(Rgba { a: (strength * solid).min(1.), ..color }),
        offset: point(px(0.), px(down)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset: false,
    }]
}

/// How the user has set up Windows to see it better. Without it, nothing is changed for that.
pub struct WindowsEase(pub Ease);

impl Global for WindowsEase {}

/// Whether Windows can draw something soft behind our windows.
struct Mica(bool);

impl Global for Mica {}

/// Without this call, and with `false`, the frame has a plain colour.
pub fn allow_mica(allowed: bool, cx: &mut App) {
    cx.set_global(Mica(allowed));
}

/// How solid the frame is. Other windows can shine through a low blur, so less of them may show.
fn solid(blur: Blur, see_through: u16) -> f32 {
    let most = match blur {
        Blur::Off => 0,
        Blur::Low => 4,
        Blur::Medium | Blur::High => 60,
    };
    1. - f32::from(see_through.min(most)) / 100.
}

/// Follows the settings, and Windows when the theme is automatic. Call it again when either changes.
pub fn apply(settings: &Settings, cx: &mut App) {
    let windows_is_dark = matches!(cx.window_appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
    // The user's own theme says itself what it is.
    let dark = theme_file::is_dark(cx).unwrap_or(match settings.theme {
        settings::Theme::Automatic => windows_is_dark,
        settings::Theme::Light => false,
        settings::Theme::Dark => true,
    });
    let changed = cx.try_global::<Colors>().is_some_and(|colors| colors.dark != dark);
    let job = changed.then(|| Job::start(events::THEME_CHANGE));
    let ease = cx.try_global::<WindowsEase>().map(|ease| ease.0);
    // The user needs a contrast theme to read, so it comes before every wish for beauty.
    let contrast = ease.and_then(|ease| ease.contrast).map(|from| theme_contrast::colors(&from));
    let mut colors = contrast.unwrap_or_else(|| {
        let mut colors = colors_of(dark, settings.accent, settings.accent_folders);
        theme_file::paint(&mut colors, cx);
        colors
    });
    let dark = colors.dark;
    // Mica is always in Windows' own theme. Under the other one, texts would be hard to read.
    if contrast.is_none() && dark == windows_is_dark && cx.try_global::<Mica>().is_some_and(|mica| mica.0) {
        colors.frame.a = solid(settings.blur, settings.see_through);
    }
    cx.set_global(colors);
    let larger = ease.map_or(1., |ease| f32::from(ease.text) / 100.);
    let text = (f32::from(settings.text_size.clamp(12, 20)) * larger).min(MOST_TEXT);
    let letters = (text / USUAL_TEXT).min(MOST_LARGER);
    // The file may be edited by hand, so nothing in it may make the app unusable.
    cx.set_global(Sizes {
        text,
        row: touch::target(f32::from(settings.row_height.clamp(28, 60)).max(text * ROW)),
        letters,
        corners: f32::from(settings.corners.min(28)),
        // Its words need as much more room.
        sidebar: (f32::from(settings.sidebar_width.clamp(180, 360)) * letters).min(360.),
        shadow: f32::from(settings.shadow.min(100)) / 100.,
        has_edges: contrast.is_some(),
    });
    Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);
    Theme::update(cx, |theme| {
        give_to_components(theme, &colors);
        theme.font_size = px(16. * letters);
    });
    cx.refresh_windows();
    if let Some(job) = job {
        job.done(None);
    }
}

/// The accent, dark enough on white or light enough on dark.
pub fn accent_color(accent: Accent, dark: bool) -> Rgba {
    rgb(match (accent, dark) {
        (Accent::Blue, false) => 0x1F_4FE0,
        (Accent::Teal, false) => 0x09_6557,
        (Accent::Green, false) => 0x1A_693B,
        (Accent::Orange, false) => 0x9C_460B,
        (Accent::Red, false) => 0xB3_2929,
        (Accent::Purple, false) => 0x6B_4FC0,
        (Accent::Blue, true) => 0x9D_B9FF,
        (Accent::Teal, true) => 0x6F_D9C6,
        (Accent::Green, true) => 0x8A_D8A4,
        (Accent::Orange, true) => 0xFF_BC8A,
        (Accent::Red, true) => 0xFF_B4AB,
        (Accent::Purple, true) => 0xCB_B8FF,
    })
}

/// The 16 colours of a terminal, in its order: black, red, green, yellow, blue, magenta, cyan and white, and the
/// same for bright ones. They are the accents, because those can be read on our panels.
pub fn terminal_colors(cx: &App) -> [Rgba; 16] {
    let colors = colors(cx);
    let accent = |accent| accent_color(accent, colors.dark);
    let [red, green, yellow] = [Accent::Red, Accent::Green, Accent::Orange].map(accent);
    let [blue, magenta, cyan] = [Accent::Blue, Accent::Purple, Accent::Teal].map(accent);
    let eight = [colors.muted, red, green, yellow, blue, magenta, cyan, colors.text];
    std::array::from_fn(|at| eight[at % 8])
}

fn colors_of(dark: bool, accent: Accent, accent_folders: bool) -> Colors {
    let mut colors = ours(dark);
    // The drawn colours already have the blue one.
    if accent != Accent::Blue {
        colors.accent = accent_color(accent, dark);
        colors.accent_text = colors.accent;
        colors.selected = mix(colors.accent, colors.panel, if dark { 0.16 } else { 0.12 });
    }
    if accent_folders {
        colors.folder_back = mix(colors.accent, rgb(0x00_0000), 0.85);
        colors.folder_front = mix(colors.accent, rgb(0xFF_FFFF), 0.75);
    }
    colors
}

/// Back and front of a folder in this colour. The same in both themes, because other programs show it too.
pub fn folder_colors(accent: Accent) -> (Rgba, Rgba) {
    let color = accent_color(accent, false);
    (mix(color, rgb(0x00_0000), 0.85), mix(color, rgb(0xFF_FFFF), 0.75))
}

/// For a sign on [`accent_color`] of the light theme, whatever the theme of the app is.
pub const ON_STRONG_ACCENT: u32 = 0xFF_FFFF;

/// `part` of one colour with the rest of the other.
pub fn mix(one: Rgba, other: Rgba, part: f32) -> Rgba {
    let mix = |one: f32, other: f32| one * part + other * (1. - part);
    Rgba { r: mix(one.r, other.r), g: mix(one.g, other.g), b: mix(one.b, other.b), a: 1. }
}

/// Our own colours, with the usual accent.
pub fn ours(dark: bool) -> Colors {
    if dark { dark_colors() } else { light_colors() }
}

fn dark_colors() -> Colors {
    let accent = accent_color(Accent::Blue, true);
    Colors {
        frame: rgb(0x0A_111C),
        behind: [rgb(0x12_1C2B), rgb(0x19_263A)],
        background: rgb(0x12_1C2B),
        panel: rgb(0x21_3047),
        raised: rgb(0x2A_3B56),
        line: rgb(0x34_455F),
        text: rgb(0xED_F2F9),
        muted: rgb(0xA9_B8CD),
        accent,
        on_accent: rgb(0x0A_111C),
        accent_text: accent,
        selected: rgb(0x2F_4570),
        danger: rgb(0xFF_B4AB),
        success: rgb(0x8A_D8A4),
        folder_back: rgb(0xE0_A526),
        folder_front: rgb(0xFF_D466),
        page: rgb(0xFF_FFFF),
        page_edge: rgb(0x7F_8EA3),
        marked: rgba(0x2B_63_C6_55),
        found: rgba(0xFF_D4_66_88),
        found_now: rgba(0xFF_7A_1A_88),
        document: rgb(0x2B_63C6),
        image: rgb(0x0B_7A68),
        video: rgb(0x6B_4FC0),
        code: rgb(0x5B_4BB7),
        sheet: rgb(0x1E_7A45),
        pdf: rgb(0xC6_2F2F),
        archive: rgb(0x7A_5200),
        dark: true,
    }
}

fn light_colors() -> Colors {
    let accent = accent_color(Accent::Blue, false);
    Colors {
        frame: rgb(0xD5_E1EC),
        behind: [rgb(0xE3_EBF3), rgb(0xEF_F4F9)],
        background: rgb(0xE3_EBF3),
        panel: rgb(0xFF_FFFF),
        raised: rgb(0xEE_F3F8),
        line: rgb(0xD5_DEE8),
        text: rgb(0x0F_1B2A),
        muted: rgb(0x4C_5C73),
        accent,
        on_accent: rgb(0xFF_FFFF),
        accent_text: accent,
        selected: rgb(0xE3_EBFF),
        danger: rgb(0xB3_261E),
        success: rgb(0x1B_6E3C),
        folder_back: rgb(0xF2_B632),
        folder_front: rgb(0xFF_D466),
        page: rgb(0xFF_FFFF),
        page_edge: rgb(0x8C_9AAB),
        dark: false,
        ..dark_colors()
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
    // Text that is selected in a box, also on a selected row.
    to.selection = color(ours.accent).opacity(0.35);
    to.overlay = color(Rgba { a: 0.34, ..rgb(0x0A_1424) });
    to.title_bar = color(ours.frame);
    to.title_bar_border = color(ours.frame);
    to.danger = color(ours.danger);
    to.slider_bar = color(ours.accent);
    to.slider_thumb = color(ours.accent);
    // The rows are like the paper of a preview, and the names above them stand out.
    let (paper, head) = if ours.dark { (ours.background, ours.raised) } else { (ours.raised, ours.background) };
    to.table = color(paper);
    to.table_even = color(paper);
    to.table_head = color(head);
    to.table_head_foreground = color(ours.muted);
    to.table_hover = color(ours.panel);
    to.table_active = color(ours.selected);
    to.table_active_border = color(ours.accent);
    to.table_row_border = color(ours.line);
}

#[cfg(test)]
#[path = "../../tests/unit/ui/theme.rs"]
mod tests;
