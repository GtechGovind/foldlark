//! The small Settings window and the list of shortcuts. A change shows at once and is saved behind it.

mod help;

pub use help::show_help;

use backend_core::settings::{Backspace, Glass, Motion, Settings, Theme};
use gpui::{
    App, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::FluentBuilder, px,
};
use gpui_component::{
    Selectable, WindowExt,
    button::{Button, ButtonVariants},
};

use crate::{
    app::{self, Backend},
    ui::{text::t, theme::colors},
};

const WIDTH: f32 = 520.;

/// Opens Settings. `open_file` shows the settings file in a text editor.
pub fn open(open_file: impl Fn(&mut Window, &mut App) + Clone + 'static, window: &mut Window, cx: &mut App) {
    window.open_dialog(cx, move |dialog, _, cx| {
        let open_file = open_file.clone();
        // Read again for every frame, so an edit of the file shows here too.
        let now = Backend::engine(cx).settings.read(Settings::clone);
        dialog.title(t("settings.title")).w(px(WIDTH)).child(
            div()
                .flex()
                .flex_col()
                .gap(px(14.))
                .pt(px(6.))
                .child(row(
                    "settings.theme",
                    now.theme,
                    [
                        (Theme::Automatic, "settings.automatic"),
                        (Theme::Light, "settings.light"),
                        (Theme::Dark, "settings.dark"),
                    ],
                    |settings, theme| settings.theme = theme,
                    cx,
                ))
                .child(row(
                    "settings.glass",
                    now.glass,
                    [
                        (Glass::Off, "settings.off"),
                        (Glass::Subtle, "settings.subtle"),
                        (Glass::Strong, "settings.strong"),
                    ],
                    |settings, glass| settings.glass = glass,
                    cx,
                ))
                .child(row(
                    "settings.motion",
                    now.motion,
                    [(Motion::Automatic, "settings.on"), (Motion::Off, "settings.off")],
                    |settings, motion| settings.motion = motion,
                    cx,
                ))
                .child(row(
                    "settings.details",
                    now.show_details,
                    [(true, "settings.on"), (false, "settings.off")],
                    |settings, on| settings.show_details = on,
                    cx,
                ))
                .child(row(
                    "settings.backspace",
                    now.backspace,
                    [(Backspace::Back, "settings.goes_back"), (Backspace::Up, "settings.goes_up")],
                    |settings, backspace| settings.backspace = backspace,
                    cx,
                ))
                .child(
                    div().flex().justify_end().pt(px(6.)).child(
                        Button::new("settings-file")
                            .ghost()
                            .label(t("settings.open_file"))
                            .on_click(move |_, window, cx| open_file(window, cx)),
                    ),
                ),
        )
    });
}

/// A name, and one button for each value.
fn row<T: Copy + PartialEq + Send + 'static, const N: usize>(
    name: &'static str,
    now: T,
    values: [(T, &'static str); N],
    set: fn(&mut Settings, T),
    cx: &App,
) -> impl IntoElement + use<T, N> {
    let colors = colors(cx);
    let buttons = values.map(|(value, label)| {
        Button::new(SharedString::from(format!("{name}-{label}")))
            .ghost()
            .label(t(label))
            .accessibility_label(format!("{}, {}", t(name), t(label)))
            .h(px(28.))
            .px(px(12.))
            .rounded(px(6.))
            .selected(value == now)
            .when(value == now, |button| button.bg(colors.selected).font_weight(FontWeight(600.)))
            .on_click(move |_, _, cx| app::change_settings(move |settings| set(settings, value), cx))
    });
    div().flex().items_center().justify_between().h(px(36.)).child(t(name)).child(
        div()
            .flex()
            .gap(px(2.))
            .p(px(3.))
            .rounded(px(8.))
            .bg(colors.background)
            .border_1()
            .border_color(colors.line)
            .children(buttons),
    )
}
