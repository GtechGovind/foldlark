//! The first line of the preview: name, facts and buttons.

use std::path::Path;

use backend_core::navigation::{is_remote, split_remote};
use gpui::{App, Context, FontWeight, IntoElement, Role, div, prelude::*, px};
use gpui_component::button::Button;

use super::{Content, Preview, Shown, panel::HEADER};
use crate::ui::{
    controls::{icon_button, text_button},
    text::{size as bytes, t, t_with},
    theme::{colors, letters},
};

pub fn header(shown: &Shown, closer: Vec<Button>, cx: &mut Context<Preview>) -> impl IntoElement + use<> {
    let muted = colors(cx).muted;
    // Only what works on a file that is here. Quick files never get here, so their buttons do not flash.
    let waits = shown.is_loading && shown.is_slow;
    // Opening an online file would download it, and a file that is gone cannot be opened.
    let can_open = !waits && !matches!(shown.content, Content::Problem("cloud_only" | "not_found"));
    let mut buttons = Vec::new();
    // Another look at the file has nothing to turn or to copy.
    if !waits && shown.closer.other.is_none() {
        buttons = shown.content.buttons(cx);
        if matches!(shown.content, Content::Picture(_)) && !is_in_bin(&shown.path) {
            let delete = icon_button("preview-delete", "trash", t("preview.delete"));
            buttons.push(delete.on_click(cx.listener(|this, _, window, cx| this.delete(window, cx))));
        }
    }
    div()
        .h(px(HEADER))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(10.))
        .pl(px(24.))
        .pr(px(16.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .id("preview-name")
                        .role(Role::Label)
                        .aria_label(shown.name.clone())
                        .truncate()
                        .text_size(letters(17., cx))
                        .line_height(px(23.))
                        .font_weight(FontWeight(660.))
                        .child(shown.name.clone()),
                )
                // Its place is kept, so that the name does not move when it is known.
                .child(
                    div()
                        .id("preview-facts")
                        .role(Role::Label)
                        .aria_label(facts(shown, cx))
                        .h(px(18.))
                        .line_height(px(18.))
                        .truncate()
                        .text_size(letters(13., cx))
                        .text_color(muted)
                        .child(facts(shown, cx)),
                ),
        )
        .child(div().flex().children(buttons).children(closer))
        .when(can_open && !is_in_bin(&shown.path) && !is_remote(&shown.path), |header| {
            let share = icon_button("preview-share", "share", t("preview.share"));
            header.child(
                share
                    .debug_selector(|| "preview-share".into())
                    .on_click(cx.listener(|this, _, window, cx| this.share(window, cx))),
            )
        })
        .when(can_open, |header| {
            let open =
                text_button("preview-open", t("preview.open"), true, cx).debug_selector(|| "preview-open".into());
            header.child(open.on_click(cx.listener(|this, _, window, cx| this.open_file(window, cx))))
        })
        .child(
            icon_button("preview-close", "close", t("preview.close"))
                .debug_selector(|| "preview-close".into())
                .on_click(cx.listener(|this, _, _, cx| this.hide(cx))),
        )
}

/// Files in there are deleted from the list, which knows where they came from.
fn is_in_bin(path: &Path) -> bool {
    path.components().any(|part| part.as_os_str().eq_ignore_ascii_case("$Recycle.Bin"))
}

/// Such as "8.4 MB, 4032 x 2688" or "4 KB, 11 lines".
fn facts(shown: &Shown, cx: &App) -> String {
    if let Some(facts) = shown.closer.facts(cx) {
        return facts;
    }
    let mut parts = shown.content.facts(cx);
    if let (true, Some(facts)) = (parts.is_empty(), shown.facts) {
        parts = vec![bytes(facts.size), format!("{} x {}", facts.width, facts.height)];
    }
    if let (true, Some((_, total)), Some(server)) = (shown.is_loading, shown.progress, server(&shown.path)) {
        return t_with("preview.on", bytes(total)).replacen("{}", &server, 1);
    }
    parts.join(", ")
}

/// The computer that has the file, such as "nas.local" of `\\\\nas.local\\photos`.
fn server(path: &Path) -> Option<String> {
    if let Some((name, _)) = split_remote(path) {
        return Some(name);
    }
    let path = path.to_str()?.strip_prefix(r"\\")?;
    path.split('\\').next().map(str::to_owned).filter(|name| !name.is_empty())
}
