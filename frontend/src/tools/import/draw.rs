//! Draws the page: the cameras, what is new on the chosen one, and where it goes.

use std::path::Path;

use backend_core::navigation::Place;
use backend_engine::operations::Source;
use gpui::{
    AnyElement, App, Context, Div, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render,
    Role, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use gpui_component::Disableable;

use super::ImportView;
use crate::{
    app::{Backend, Command},
    ui::{
        controls::{component_icon, pressable, text_button},
        icons::icon,
        motion::spinner,
        text::{number, size, t, t_with},
        theme::{colors, letters},
    },
};

/// Why a camera cannot be read, in words.
pub fn reason(code: &str) -> &'static str {
    match code {
        "access_denied" => "tools.import.locked",
        "drive_gone" | "not_found" => "tools.import.gone",
        _ => "tools.import.failed",
    }
}

/// As its owner named it.
pub fn name(camera: &Source) -> String {
    match camera {
        Source::Card(root) => t_with("tools.import.card", root.to_string_lossy().trim_end_matches('\\')),
        Source::Phone(phone) if phone.name.is_empty() => t("tools.import.phone").into(),
        Source::Phone(phone) => phone.name.clone(),
    }
}

impl Render for ImportView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match (&self.cameras, &self.chosen, &self.browse) {
            (None, ..) => middle("usb", t("tools.import.looking"), true, cx),
            (Some(_), None, _) => middle("usb", t("tools.import.none"), false, cx),
            (_, Some(_), Some(browse)) => self.files_of_phone(browse, cx),
            (_, Some(camera), None) => self.camera(camera, cx),
        };
        let title = t("tools.import.title");
        div()
            .id("import")
            .role(Role::Group)
            .aria_label(title)
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .gap(px(20.))
            .px(px(24.))
            .py(px(18.))
            .text_color(colors(cx).text)
            .text_size(letters(15., cx))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let is_up = matches!(event.keystroke.key.as_str(), "escape" | "backspace");
                if is_up && this.browse.is_some() {
                    this.go_up(window, cx);
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .id("import-title")
                    .role(Role::Heading)
                    .aria_label(title)
                    .text_size(letters(24., cx))
                    .font_weight(FontWeight(680.))
                    .child(title),
            )
            .children(self.browse.is_none().then(|| self.cameras(cx)))
            .child(content)
    }
}

impl ImportView {
    fn cameras(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let rows = self.cameras.iter().flatten().enumerate().map(|(at, camera)| {
            let (is_chosen, camera) = (self.chosen.as_ref() == Some(camera), camera.clone());
            let name = SharedString::from(name(&camera));
            pressable(("camera", at), name.clone(), cx)
                .debug_selector(move || format!("camera-{at}"))
                .role(Role::Tab)
                .aria_selected(is_chosen)
                .h(px(40.))
                .px(px(14.))
                .gap(px(10.))
                .rounded(px(11.))
                .cursor_pointer()
                .font_weight(FontWeight(if is_chosen { 640. } else { 500. }))
                .when(is_chosen, |row| row.bg(colors.selected))
                .hover(|row| row.bg(colors.selected))
                .child(icon(if matches!(camera, Source::Card(_)) { "drive" } else { "usb" }, px(20.)))
                .child(div().max_w(px(260.)).truncate().child(name))
                .on_click(cx.listener(move |this, _, _, cx| this.choose(Some(camera.clone()), cx)))
        });
        let rows: Vec<_> = rows.collect();
        div()
            .id("cameras")
            .role(Role::TabList)
            .aria_label(t("tools.import.devices"))
            .flex()
            .flex_wrap()
            .gap(px(6.))
            .children(rows)
    }

    fn camera(&self, camera: &Source, cx: &mut Context<Self>) -> AnyElement {
        let show = text_button("show-files", t("tools.import.browse"), false, cx).icon(component_icon("folder"));
        let show = match camera.clone() {
            Source::Card(root) => show.on_click(cx.listener(move |this, _, window, cx| {
                let (run, root) = (this.run.clone(), root.clone());
                window.defer(cx, move |window, cx| run(Command::Go(Place::Folder(root)), window, cx));
            })),
            Source::Phone(_) => show.on_click(cx.listener(|this, _, window, cx| this.browse(Vec::new(), window, cx))),
        };
        let main = match self.found {
            Err(_) => text_button("look-again", t("tools.import.again"), true, cx)
                .icon(component_icon("refresh"))
                .on_click(cx.listener(|this, _, _, cx| this.look_again(cx))),
            Ok(_) => {
                let words = if self.is_importing { "tools.import.running" } else { "tools.import.start" };
                text_button("import-start", t(words), true, cx)
                    .icon(component_icon("download"))
                    .disabled(!self.can_import())
                    .on_click(cx.listener(|this, _, window, cx| this.start(window, cx)))
            }
        };
        div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(self.counts(cx))
            .child(self.folder_row(cx))
            .child(div().flex().flex_wrap().gap(px(10.)).child(main).child(show))
            .into_any_element()
    }

    /// Such as "128 new (1.4 GB)" and "2,000 already here".
    fn counts(&self, cx: &App) -> AnyElement {
        let (head, below) = match self.found {
            Err(code) => (t(reason(code)).to_owned(), String::new()),
            Ok(found) => {
                let head = match found.new {
                    0 if !found.is_done => t("tools.import.reading").into(),
                    0 if found.unsure == 0 => t("tools.import.nothing").into(),
                    new => format!("{} ({})", t_with("tools.import.new", number(new)), size(found.new_size)),
                };
                let below = [("tools.import.here", found.here), ("tools.import.unsure", found.unsure)];
                let below = below.into_iter().filter(|(_, count)| *count > 0);
                (head, below.map(|(key, count)| t_with(key, number(count))).collect::<Vec<_>>().join(", "))
            }
        };
        let is_counting = self.found.is_ok_and(|found| !found.is_done);
        div()
            .id("found")
            .role(Role::Status)
            .aria_label(format!("{head} {below}"))
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .text_size(letters(20., cx))
                    .font_weight(FontWeight(640.))
                    .child(head)
                    .children(is_counting.then(|| spinner(18., cx))),
            )
            .child(div().text_color(colors(cx).muted).child(below))
            .into_any_element()
    }

    fn folder_row(&self, cx: &mut Context<Self>) -> Div {
        let engine = Backend::engine(cx);
        let folder = engine.photos.import_folder(&engine.settings);
        let shown = folder.as_deref().map_or_else(|| t("tools.import.no_folder").into(), path_text);
        let change = text_button("import-to", t("tools.import.change"), false, cx);
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(12.))
            .child(div().font_weight(FontWeight(500.)).child(t("tools.import.to")))
            .child(div().min_w_0().max_w(px(420.)).truncate().text_color(colors(cx).muted).child(shown))
            .child(change.on_click(cx.listener(|this, _, window, cx| this.change_folder(window, cx))))
    }
}

fn path_text(path: &Path) -> String {
    path.display().to_string()
}

/// A sign and a sentence in the middle of the page.
fn middle(sign: &'static str, text: &'static str, is_busy: bool, cx: &App) -> AnyElement {
    div()
        .id("import-words")
        .role(Role::Status)
        .aria_label(text)
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(12.))
        .pb(px(60.))
        .child(if is_busy {
            spinner(28., cx)
        } else {
            icon(sign, px(40.)).text_color(colors(cx).muted).into_any_element()
        })
        .child(
            div().max_w(px(320.)).text_center().text_size(letters(16., cx)).font_weight(FontWeight(640.)).child(text),
        )
        .into_any_element()
}
