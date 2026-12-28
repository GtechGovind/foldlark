//! What a folder holds with everything inside: how much, and its newest files.

use std::{path::PathBuf, time::SystemTime};

use backend_core::items::{calendar, day_of};
use backend_engine::media::{Inside, NewFile};
use gpui::{
    AnyElement, Context, EventEmitter, FontWeight, IntoElement, Render, ScrollHandle, SharedString, Task, Window, div,
    prelude::*, px,
};

use super::sheet::{lines, part, scroll_by_key, sheet};
use crate::{
    app::Backend,
    files::{kind_icon, words::Kind},
    ui::{
        controls::pressable,
        text::{number, size, t},
        theme::{colors, letters},
    },
};

/// The user wants to see this file.
pub struct ShowFile(pub PathBuf);

pub struct FolderLook {
    folder: PathBuf,
    inside: Inside,
    offset: i64,
    scroll: ScrollHandle,
    _reading: Option<Task<()>>,
}

impl EventEmitter<ShowFile> for FolderLook {}

impl FolderLook {
    pub fn new(folder: PathBuf, cx: &mut Context<Self>) -> Self {
        let engine = Backend::engine(cx);
        // Without a thread the page stays at zero, as for an empty folder that is still read.
        let reading = engine.media.inside(folder.clone()).ok().map(|reading| {
            cx.spawn(async move |this, cx| {
                while let Some(inside) = reading.next().await {
                    let shown = this.update(cx, |this: &mut Self, cx| {
                        this.inside = inside;
                        cx.notify();
                    });
                    if shown.is_err() {
                        return;
                    }
                }
            })
        });
        let offset = engine.files.clock_offset();
        Self { folder, inside: Inside::default(), offset, scroll: ScrollHandle::new(), _reading: reading }
    }

    /// Such as "1.4 GB", with a sign that there is more while it is added up.
    pub fn words(&self) -> String {
        let words = size(self.inside.sum.size);
        if self.inside.is_done { words } else { format!("{words} …") }
    }

    #[cfg(test)]
    pub fn inside(&self) -> &Inside {
        &self.inside
    }

    /// Returns whether the key did something here.
    pub fn key(&self, key: &str, cx: &mut Context<Self>) -> bool {
        cx.notify();
        scroll_by_key(&self.scroll, key)
    }

    fn newest(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.inside.newest.is_empty() {
            return None;
        }
        let rows: Vec<_> =
            self.inside.newest.iter().enumerate().map(|(at, file)| self.new_file(at, file, cx)).collect();
        Some(part("preview.inside.newest", cx).children(rows).into_any_element())
    }

    fn new_file(&self, at: usize, file: &NewFile, cx: &mut Context<Self>) -> AnyElement {
        let colors = colors(cx);
        // From this folder on, so that two files with the same name can be told apart.
        let below = file.path.strip_prefix(&self.folder).unwrap_or(&file.path);
        let name = SharedString::from(below.to_string_lossy().into_owned());
        let ending = below.extension().map(|ending| ending.to_string_lossy().into_owned()).unwrap_or_default();
        let facts = format!("{}, {}", exact(file.modified, self.offset), size(file.size));
        let path = file.path.clone();
        pressable(("preview-new-file", at), format!("{name}, {facts}"), cx)
            .debug_selector(move || format!("preview-new-file-{at}"))
            .flex()
            .items_center()
            .gap(px(12.))
            .h(px(36.))
            .px(px(8.))
            .mx(px(-8.))
            .rounded(px(10.))
            .cursor_pointer()
            .hover(|row| row.bg(colors.selected))
            .child(kind_icon(Kind::of_ending(&ending), 20., cx))
            .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight(520.)).child(name))
            .child(div().flex_none().text_size(letters(13., cx)).text_color(colors.muted).child(facts))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(ShowFile(path.clone()))))
            .into_any_element()
    }
}

impl Render for FolderLook {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sum = self.inside.sum;
        let count = |number_of: u64| SharedString::from(number(number_of as usize));
        let mut facts = vec![
            ("preview.inside.files", count(sum.files)),
            ("preview.inside.folders", count(sum.folders)),
            ("preview.sheet.size", self.words().into()),
            ("preview.inside.on_disk", size(sum.on_disk).into()),
        ];
        if sum.unread > 0 {
            facts.push(("preview.inside.unread", count(sum.unread)));
        }
        let parts = [Some(lines("preview.inside", &facts, cx)), self.newest(cx)];
        sheet("preview-folder", t("preview.folder"), parts.into_iter().flatten().collect(), &self.scroll)
    }
}

/// Such as "2 Dec 2026, 09:15". `offset` is what the user's clock adds to world time, in seconds.
pub fn exact(date: SystemTime, offset: i64) -> String {
    let (year, month, day) = calendar(day_of(date, offset));
    let month = t(crate::files::words::MONTHS[month - 1]);
    let day = t("files.date.short").replacen("{day}", &day.to_string(), 1).replacen("{}", month, 1);
    format!("{day} {year}, {}", crate::files::words::clock(date, offset))
}
