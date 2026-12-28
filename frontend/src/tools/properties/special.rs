//! What only some items have: the parts of a shortcut, the folders of a library, and how a folder looks.

use std::path::Path;

use backend_core::{operations::edits::Field, settings::Accent};
use backend_engine::properties::Value;
use gpui::{AnyElement, Context, IntoElement, PathPromptOptions, Rgba, SharedString, Window, div, prelude::*, px};
use gpui_component::{Disableable, input::Input};

use super::{
    Properties,
    draw::{line, typing_box},
};
use crate::{
    app::Backend,
    ui::{
        controls::{icon_button, pressable, text_button},
        text::{t, t_with},
        theme::{colors, folder_colors},
    },
};

const SHORTCUT: [(Field, &str); 4] = [
    (Field::ShortcutTarget, "properties.shortcut.target"),
    (Field::ShortcutArguments, "properties.shortcut.arguments"),
    (Field::ShortcutFolder, "properties.shortcut.folder"),
    (Field::ShortcutComment, "properties.shortcut.comment"),
];

const COLORS: [(Accent, &str); 6] = [
    (Accent::Blue, "properties.look.blue"),
    (Accent::Teal, "properties.look.teal"),
    (Accent::Green, "properties.look.green"),
    (Accent::Orange, "properties.look.orange"),
    (Accent::Red, "properties.look.red"),
    (Accent::Purple, "properties.look.purple"),
];

/// Files that can have icons inside.
const ICONS: [&str; 4] = ["ico", "exe", "dll", "icl"];

impl Properties {
    /// Makes the boxes for a shortcut, once its values are known.
    pub(super) fn add_shortcut_boxes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (field, _) in SHORTCUT {
            if let Some(value) = self.before(&field).cloned() {
                self.add_box(field, &value, window, cx);
            }
        }
    }

    pub(super) fn special(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let shortcut: Vec<_> = SHORTCUT.iter().filter_map(|(field, label)| self.typing(label, field, cx)).collect();
        div().children(shortcut).children(self.library(cx)).children(self.look(cx))
    }

    /// A box to type in, with its name. `None` when this field has none.
    pub(super) fn typing(&self, label: &'static str, field: &Field, cx: &Context<Self>) -> Option<AnyElement> {
        let input = Input::new(&self.text_box(field)?.input).aria_label(t(label)).appearance(false).px_0().flex_1();
        let boxed = typing_box(cx).debug_selector(move || label.into()).child(input);
        Some(line(label, cx).child(boxed).into_any_element())
    }

    fn library(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let now = self.now(&Field::LibraryFolders)?;
        let folders: Vec<String> = now.text().unwrap_or_default().lines().map(str::to_owned).collect();
        let rows: Vec<_> = folders
            .iter()
            .enumerate()
            .map(|(at, folder)| {
                let label = t_with("properties.library.remove", folder);
                let remove = icon_button(("library-remove", at), "close", label)
                    // Windows cannot keep a library without a folder.
                    .disabled(folders.len() == 1)
                    .debug_selector(move || format!("library-remove-{at}"))
                    .on_click(cx.listener(move |this, _, _, cx| this.change_library(|all| drop(all.remove(at)), cx)));
                div()
                    .flex()
                    .items_center()
                    .min_h(px(38.))
                    .child(div().flex_1().min_w_0().truncate().child(folder.clone()))
                    .child(remove)
            })
            .collect();
        let add = text_button("library-add", t("properties.library.add"), false, cx)
            .debug_selector(|| "library-add".into())
            .on_click(cx.listener(|this, _, window, cx| this.ask_for_folders(window, cx)));
        let list = div().flex_1().min_w_0().flex().flex_col().items_start().gap(px(4.));
        let list = list.child(div().w_full().children(rows)).child(add);
        Some(line("properties.library", cx).items_start().child(list))
    }

    fn change_library(&mut self, work: impl FnOnce(&mut Vec<String>), cx: &mut Context<Self>) {
        let Some(now) = self.now(&Field::LibraryFolders) else { return };
        let mut folders: Vec<String> = now.text().unwrap_or_default().lines().map(str::to_owned).collect();
        work(&mut folders);
        self.change(Field::LibraryFolders, Some(folders.join("\n")), cx);
    }

    fn ask_for_folders(&mut self, window: &Window, cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: false, directories: true, multiple: true, prompt: None };
        let chosen = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |this, cx| {
            // Nothing comes when the user closes the question.
            let Ok(Ok(Some(folders))) = chosen.await else { return };
            // The window may be closed by now.
            let _ = this.update(cx, |this, cx| this.add_to_library(&folders, cx));
        })
        .detach();
    }

    pub(super) fn add_to_library(&mut self, chosen: &[std::path::PathBuf], cx: &mut Context<Self>) {
        self.change_library(
            |folders| {
                for folder in chosen.iter().filter_map(|folder| folder.to_str()) {
                    if !folders.iter().any(|known| known.eq_ignore_ascii_case(folder)) {
                        folders.push(folder.to_owned());
                    }
                }
            },
            cx,
        );
    }

    /// The colour or icon of one folder.
    fn look(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let now = self.now(&Field::FolderIcon)?;
        let media = Backend::engine(cx).media;
        let ring = colors(cx).text;
        let dots = COLORS.into_iter().map(|(accent, label)| {
            let (back, front) = folder_colors(accent);
            let file = media.colored_folder_file(bytes(back), bytes(front));
            let is_chosen = now.text().is_some_and(|now| Field::FolderIcon.is_same(Some(now), Some(&first_in(&file))));
            pressable(label, t(label), cx)
                .debug_selector(move || label.into())
                .aria_selected(is_chosen)
                .size(px(32.))
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .child(
                    div()
                        .size(px(20.))
                        .rounded_full()
                        .bg(front)
                        .when(is_chosen, |dot| dot.border_2().border_color(ring)),
                )
                .on_click(cx.listener(move |this, _, window, cx| this.choose_color(accent, window, cx)))
        });
        let usual = text_button("look-usual", t("properties.look.usual"), false, cx)
            .disabled(now == Value::Same(None))
            .debug_selector(|| "look-usual".into())
            .on_click(cx.listener(|this, _, _, cx| this.change(Field::FolderIcon, None, cx)));
        let choose = text_button("look-choose", t("properties.look.choose"), false, cx)
            .debug_selector(|| "look-choose".into())
            .on_click(cx.listener(|this, _, window, cx| this.ask_for_icon(window, cx)));
        let own = now.text().and_then(|now| {
            let (file, _) = now.rsplit_once(',')?;
            let name = Path::new(file).file_name()?.to_string_lossy().into_owned();
            // Our own files have names that say nothing to people.
            (!name.starts_with("folder-")).then(|| div().truncate().child(SharedString::from(name)))
        });
        let buttons = div().flex().items_center().gap(px(8.)).child(choose).child(usual).children(own);
        let all = div().flex_1().min_w_0().flex().flex_col().gap(px(6.)).py(px(4.));
        Some(line("properties.look", cx).items_start().child(all.child(div().flex().children(dots)).child(buttons)))
    }

    /// The icon file is made first. The folder itself changes only with Save.
    fn choose_color(&mut self, accent: Accent, window: &Window, cx: &mut Context<Self>) {
        let (back, front) = folder_colors(accent);
        let making = Backend::engine(cx).media.colored_folder(bytes(back), bytes(front));
        cx.spawn_in(window, async move |this, cx| {
            let made = match making {
                Ok(making) => making.next().await.flatten(),
                Err(_) => None,
            };
            // The window may be closed by now.
            let _ = this.update(cx, |this, cx| match made {
                Some(file) => this.change(Field::FolderIcon, Some(first_in(&file)), cx),
                None => crate::window::tell("properties.look.problem", cx),
            });
        })
        .detach();
    }

    fn ask_for_icon(&mut self, window: &Window, cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: true, directories: false, multiple: false, prompt: None };
        let chosen = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(files))) = chosen.await else { return };
            let _ = this.update(cx, |this, cx| this.use_icon(&files, cx));
        })
        .detach();
    }

    pub(super) fn use_icon(&mut self, files: &[std::path::PathBuf], cx: &mut Context<Self>) {
        let has_icons = |file: &&std::path::PathBuf| {
            file.extension().is_some_and(|ending| ICONS.iter().any(|known| ending.eq_ignore_ascii_case(known)))
        };
        match files.first().filter(has_icons) {
            Some(file) => self.change(Field::FolderIcon, Some(first_in(file)), cx),
            None => crate::window::tell("properties.look.no_icon", cx),
        }
    }
}

/// The first icon of a file, as Windows writes it.
fn first_in(file: &Path) -> String {
    format!("{},0", file.display())
}

fn bytes(color: Rgba) -> [u8; 3] {
    [color.r, color.g, color.b].map(|part| (part * 255.).round() as u8)
}
