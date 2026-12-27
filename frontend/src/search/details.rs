//! The part beside the list, about the selected result, and the pictures of all results.

use std::time::SystemTime;

use backend_core::items::ItemKind;
use backend_engine::search::Found;
use gpui::{AnyElement, App, Context, FontWeight, IntoElement, Pixels, Rgba, SharedString, div, img, prelude::*, px};
use gpui_component::button::{Button, ButtonVariants};

use super::{
    Palette,
    results::Choice,
    view::key_text,
    words::{changed, reason_key, size},
};
use crate::ui::{icons, text::t, theme::Colors};

impl Palette {
    /// Beside the list: more about the selected result, and what can be done with it.
    pub fn details(&self, colors: &Colors, cx: &Context<Self>) -> Option<impl IntoElement> {
        let choice = self.selected()?;
        let about = match choice {
            Choice::Command(_, Some(needs)) => t(reason_key(*needs)).into(),
            Choice::File(found) => about_file(found),
            _ => choice.kind_name().into(),
        };
        let open = t(if matches!(choice, Choice::Command(..)) { "search.run" } else { "search.open" });
        let action = |id: &'static str, name, keys: &str, reveal| {
            let shown = choice.clone();
            Button::new(id)
                .ghost()
                .w_full()
                .h(px(36.))
                .accessibility_label(name)
                .child(div().flex_1().text_size(px(13.5)).child(name))
                .child(key_text(keys.to_owned(), colors))
                .on_click(cx.listener(move |this, _, window, cx| this.choose(shown.clone(), reveal, window, cx)))
        };
        let enter = t("search.key.enter");
        Some(
            div()
                .w(px(330.))
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(16.))
                .p(px(20.))
                .border_l_1()
                .border_color(colors.line)
                .child(
                    div()
                        .h(px(190.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(10.))
                        .bg(colors.background)
                        .child(self.picture_of(choice, px(84.), colors, cx)),
                )
                .child(
                    div()
                        .child(
                            div()
                                .line_clamp(3)
                                .text_size(px(16.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(choice.name().to_owned()),
                        )
                        .child(div().pt(px(3.)).text_size(px(13.)).text_color(colors.muted).child(about)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .when(!choice.is_blocked(), |list| list.child(action("open", open, enter, false)))
                        .when(matches!(choice, Choice::File(_)), |list| {
                            let keys = format!("{} {enter}", t("search.key.ctrl"));
                            list.child(action("reveal", t("search.reveal"), &keys, true))
                        }),
                ),
        )
    }

    pub fn picture_of(&self, choice: &Choice, size: Pixels, colors: &Colors, cx: &App) -> AnyElement {
        let line = |name| icons::icon(name, size).text_color(colors.muted).into_any_element();
        match choice {
            Choice::Command(_, Some(_)) => line("terminal"),
            Choice::Command(..) => icons::icon("terminal", size).text_color(colors.accent_text).into_any_element(),
            Choice::Page(_) => line("gear"),
            Choice::App(app) => match self.icons.get(&app.launch_id) {
                Some(Some(icon)) => img(icon.clone()).size(size).flex_none().into_any_element(),
                _ => line("grid"),
            },
            Choice::File(found) if found.item.kind == ItemKind::Folder => icons::folder(size, cx).into_any_element(),
            Choice::File(found) => icons::file(file_color(found.item.ending(), colors), size).into_any_element(),
        }
    }
}

/// Such as "64 KB, changed 2 hours ago".
fn about_file(found: &Found) -> SharedString {
    let item = &found.item;
    let first = if item.kind == ItemKind::Folder { t("search.kind.folder").into() } else { size(item.size) };
    match item.modified {
        Some(time) => format!("{first}, {}", changed(time, SystemTime::now())).into(),
        None => first.into(),
    }
}

fn file_color(ending: &str, colors: &Colors) -> Rgba {
    match ending.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "heic" | "avif" | "svg" | "bmp" | "tif" | "tiff" => colors.image,
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "mp3" | "wav" | "flac" | "m4a" | "ogg" => colors.video,
        "xlsx" | "xls" | "csv" | "ods" => colors.sheet,
        "pdf" => colors.pdf,
        "zip" | "7z" | "rar" | "tar" | "gz" | "iso" => colors.archive,
        "rs" | "js" | "ts" | "py" | "c" | "cpp" | "h" | "cs" | "java" | "go" | "html" | "css" | "json" | "toml"
        | "yaml" | "yml" | "xml" | "ps1" | "bat" | "sh" | "exe" => colors.code,
        _ => colors.document,
    }
}
