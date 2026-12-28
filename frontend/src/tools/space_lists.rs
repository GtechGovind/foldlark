//! What can be cleaned up, and empty folders. Nothing is deleted without a tick and a yes.

use std::ops::Range;

use backend_core::items::ItemPath;
use backend_engine::leftovers::Kind;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Role, StatefulInteractiveElement,
    Styled, Window, div, prelude::FluentBuilder, px, uniform_list,
};
use gpui_component::Disableable;

use super::{
    page::{INSIDE, message, note, waiting},
    space::{LEAST, ListState, Show, SpaceView, sum},
};
use crate::{
    app::{Backend, Command, FileWork},
    ui::{
        controls::{icon_button, pressable, text_button},
        icons::icon,
        text::{number, size, t, t_with},
        theme::{colors, letters},
        touch,
    },
};

const ROW: f32 = 52.;

/// A row with a tick.
#[derive(Clone, Debug)]
pub(super) struct Line {
    pub path: ItemPath,
    /// What to delete for it.
    pub items: Vec<ItemPath>,
    pub bytes: u64,
    /// `None` for an empty folder.
    pub kind: Option<Kind>,
}

impl SpaceView {
    fn begin(&mut self) {
        self.lines.clear();
        self.ticked.clear();
        self.list_state = ListState::Reading;
    }

    pub(super) fn read_leftovers(&mut self, cx: &mut Context<Self>) {
        self.begin();
        let Ok(running) = Backend::engine(cx).drives.leftovers() else {
            self.list_state = ListState::Failed("failed");
            return;
        };
        self.reading = cx.spawn(async move |view, cx| {
            while let Some(found) = running.next().await {
                let shown = view.update(cx, |view, cx| {
                    view.lines.extend(found.into_iter().map(|found| Line {
                        path: found.path,
                        items: found.items,
                        bytes: found.bytes,
                        kind: Some(found.kind),
                    }));
                    cx.notify();
                });
                if shown.is_err() {
                    return;
                }
            }
            // The page may be closed by now.
            let _ = view.update(cx, |view, cx| {
                view.list_state = ListState::Done { has_more: false };
                cx.notify();
            });
        });
    }

    pub(super) fn read_empty(&mut self, cx: &mut Context<Self>) {
        self.begin();
        let Some(at) = self.at.clone() else { return };
        let Ok(running) = Backend::engine(cx).search.empty_folders(at) else {
            self.list_state = ListState::Failed("failed");
            return;
        };
        self.reading = cx.spawn(async move |view, cx| {
            let answer = running.next().await.unwrap_or(Err("failed"));
            // The page may be closed by now.
            let _ = view.update(cx, |view, cx| {
                match answer {
                    Ok(empty) => {
                        let line = |path: ItemPath| Line { items: vec![path.clone()], path, bytes: 0, kind: None };
                        view.lines = empty.folders.into_iter().map(line).collect();
                        view.list_state = ListState::Done { has_more: empty.has_more };
                    }
                    Err(code) => view.list_state = ListState::Failed(code),
                }
                cx.notify();
            });
        });
    }

    fn tick(&mut self, path: &ItemPath, cx: &mut Context<Self>) {
        if !self.ticked.remove(path) {
            self.ticked.insert(path.clone());
        }
        cx.notify();
    }

    fn tick_all(&mut self, cx: &mut Context<Self>) {
        if self.ticked.len() == self.lines.len() {
            self.ticked.clear();
        } else {
            self.ticked = self.lines.iter().map(|line| line.path.clone()).collect();
        }
        cx.notify();
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ticked = self.lines.iter().filter(|line| self.ticked.contains(&line.path));
        let items: Vec<ItemPath> = ticked.flat_map(|line| line.items.iter().cloned()).collect();
        if !items.is_empty() {
            self.send(Command::Work(FileWork::DeleteAsking(items)), window, cx);
        }
    }

    pub(super) fn list_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let is_done = matches!(self.list_state, ListState::Done { .. });
        let has_more = self.list_state == ListState::Done { has_more: true };
        if let ListState::Failed(code) = self.list_state {
            return self.failed(code, cx);
        }
        if self.lines.is_empty() {
            let (nothing, looking) = match self.show {
                Show::Empty => ("tools.space.none_empty", "tools.space.looking_empty"),
                _ => ("tools.space.none_left", "tools.space.looking"),
            };
            return match is_done {
                true => message("check", t(nothing), Vec::new(), cx).into_any_element(),
                false => waiting(looking, cx),
            };
        }
        let ticked = self.lines.iter().filter(|line| self.ticked.contains(&line.path));
        let (count, bytes) = ticked.fold((0, 0), |(count, bytes), line| (count + 1, bytes + line.bytes));
        let all = count == self.lines.len();
        let line = match (count, self.show) {
            (0, Show::Empty) => t_with("tools.space.found_empty", number(self.lines.len())),
            (0, _) => [
                t_with("tools.space.found_left", number(self.lines.len())),
                size(self.lines.iter().map(|line| line.bytes).sum()),
            ]
            .join(", "),
            (_, Show::Empty) => t_with("tools.space.ticked", number(count)),
            _ => sum(count, bytes),
        };
        let line = match (is_done, has_more) {
            (false, _) => [&line, t("tools.space.reading")].join(". "),
            (true, true) => [&line, t("tools.space.more")].join(". "),
            _ => line,
        };
        let every = text_button("space-all", t(if all { "tools.space.untick" } else { "tools.space.tick" }), false, cx)
            .debug_selector(|| "space-all".into())
            .on_click(cx.listener(|view, _, _, cx| view.tick_all(cx)));
        let delete = text_button("space-delete", t("tools.space.delete"), true, cx)
            .debug_selector(|| "space-delete".into())
            .disabled(count == 0)
            .on_click(cx.listener(|view, _, window, cx| view.delete(window, cx)));
        let head = div()
            .flex_none()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .pr(px(INSIDE))
            .child(note(line, cx).flex_1())
            .child(every)
            .child(delete);
        let rows = cx.processor(|view, rows: Range<usize>, _: &mut Window, cx| view.rows(rows, cx));
        div()
            .flex_1()
            .min_h(px(LEAST))
            .flex()
            .flex_col()
            .child(head)
            .child(uniform_list("space-lines", self.lines.len(), rows).flex_1().min_h_0())
            .into_any_element()
    }

    fn rows(&self, rows: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        // The list may be shorter than when it was measured.
        let shown = self.lines.get(rows.start..rows.end.min(self.lines.len())).unwrap_or_default();
        shown.iter().zip(rows).map(|(line, at)| self.row(at, line, cx)).collect()
    }

    fn row(&self, at: usize, line: &Line, cx: &mut Context<Self>) -> AnyElement {
        let colors = colors(cx);
        let (path, is_ticked) = (line.path.clone(), self.ticked.contains(&line.path));
        let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
        let folder = path.parent().map(|folder| folder.to_string_lossy().into_owned()).unwrap_or_default();
        let kind = line.kind.map(|kind| {
            t(match kind {
                Kind::Temporary => "tools.space.temporary",
                Kind::Cache => "tools.space.cache",
                Kind::OldDownload => "tools.space.old_download",
            })
        });
        let bytes = line.kind.map(|_| size(line.bytes));
        let label = [Some(name.as_str()), kind, bytes.as_deref(), Some(&folder)];
        let label = label.into_iter().flatten().collect::<Vec<_>>().join(", ");
        let tick = div()
            .size(px(18.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(5.))
            .border_1()
            .border_color(colors.muted)
            .when(is_ticked, |tick| {
                tick.border_color(colors.accent)
                    .bg(colors.accent)
                    .child(icon("check", px(13.)).text_color(colors.on_accent))
            });
        let ticked = path.clone();
        let row = pressable(("space-line", at), label, cx)
            .role(Role::CheckBox)
            .aria_toggled(is_ticked.into())
            .debug_selector(|| format!("space-line-{at}"))
            .flex_1()
            .min_w_0()
            .h_full()
            .px(px(INSIDE - 1.))
            .gap(px(12.))
            .rounded(px(10.))
            .cursor_pointer()
            .hover(move |row| row.bg(colors.raised))
            .child(tick)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().font_weight(FontWeight(500.)).child(name.clone()))
                    .child(div().truncate().text_size(letters(12.5, cx)).text_color(colors.muted).child(folder)),
            )
            .children(kind.map(|kind| div().flex_none().text_color(colors.muted).child(kind)))
            .children(bytes.map(|bytes| div().w(px(90.)).flex_none().text_right().child(bytes)))
            .on_click(cx.listener(move |view, _, _, cx| view.tick(&ticked, cx)));
        let show = icon_button(("space-show", at), "folder-open", t_with("tools.space.show_file", &name))
            .on_click(cx.listener(move |view, _, window, cx| view.send(Command::Reveal(path.clone()), window, cx)));
        div()
            .w_full()
            .h(px(touch::target(letters(ROW, cx).into())))
            .pr(px(INSIDE))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(row)
            .child(show)
            .into_any_element()
    }
}
