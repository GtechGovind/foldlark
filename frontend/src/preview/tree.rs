//! JSON as lines that fold.

use std::collections::HashSet;

use backend_core::preview::write_json;
use backend_engine::media::{JsonLine, JsonValue};
use gpui::{
    Context, IntoElement, Role, ScrollStrategy, SharedString, UniformListScrollHandle, Window, div, prelude::*, px,
    uniform_list,
};
use gpui_component::scroll::Scrollbar;

use super::panel::SIDE;
use crate::ui::{
    icons::icon,
    text::{number, t, t_with},
    theme::{MONO, colors, sizes},
};

const ROW: f32 = 26.;
const STEP_IN: f32 = 18.;
/// Longer texts are cut off at the edge of the panel anyway.
const LONGEST: usize = 500;
/// A file with more lines opens with only its first steps unfolded.
const FEW: usize = 500;
const OPEN_STEPS: usize = 2;
/// Rows that a page key moves.
const PAGE: usize = 15;

pub struct TreeView {
    lines: Vec<JsonLine>,
    folded: HashSet<usize>,
    /// The lines that no fold hides.
    visible: Vec<usize>,
    /// The one that the keys act on, of `visible`.
    now: usize,
    scroll: UniformListScrollHandle,
}

impl TreeView {
    pub fn new(lines: Vec<JsonLine>) -> Self {
        let is_deep = |line: &JsonLine| lines.len() > FEW && line.depth >= OPEN_STEPS && line.inside > 0;
        let folded = lines.iter().enumerate().filter(|(_, line)| is_deep(line)).map(|(at, _)| at).collect();
        let scroll = UniformListScrollHandle::new();
        let mut this = Self { lines, folded, visible: Vec::new(), now: 0, scroll };
        this.look_again();
        this
    }

    pub fn values(&self) -> usize {
        self.lines.len()
    }

    /// The whole file with one value on each line.
    pub fn all(&self) -> String {
        write_json(&self.lines)
    }

    /// The value of the current line. Text comes without its quotes.
    pub fn current(&self) -> Option<String> {
        let at = *self.visible.get(self.now)?;
        Some(match &self.lines[at].value {
            JsonValue::Text(text) => text.clone(),
            _ => write_json(&self.lines[at..]),
        })
    }

    fn look_again(&mut self) {
        self.visible.clear();
        let mut at = 0;
        while at < self.lines.len() {
            self.visible.push(at);
            at += if self.folded.contains(&at) { self.lines[at].inside + 1 } else { 1 };
        }
    }

    fn go_to(&mut self, row: usize, cx: &mut Context<Self>) {
        self.now = row.min(self.visible.len().saturating_sub(1));
        self.scroll.scroll_to_item(self.now, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn fold(&mut self, row: usize, folds: Option<bool>, cx: &mut Context<Self>) {
        let Some(at) = self.visible.get(row).copied() else { return };
        self.now = row;
        let is_folded = self.folded.contains(&at);
        let folds = folds.unwrap_or(!is_folded);
        if self.lines[at].inside > 0 && folds != is_folded {
            if folds {
                self.folded.insert(at)
            } else {
                self.folded.remove(&at)
            };
            self.look_again();
        }
        cx.notify();
    }

    /// Returns whether the key did something here.
    pub fn key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        match key {
            "up" => self.go_to(self.now.saturating_sub(1), cx),
            "down" => self.go_to(self.now + 1, cx),
            "pageup" => self.go_to(self.now.saturating_sub(PAGE), cx),
            "pagedown" => self.go_to(self.now + PAGE, cx),
            "home" => self.go_to(0, cx),
            "end" => self.go_to(usize::MAX, cx),
            "enter" => self.fold(self.now, None, cx),
            // With Shift. Alone they go to another file.
            "left" => self.fold(self.now, Some(true), cx),
            "right" => self.fold(self.now, Some(false), cx),
            _ => return false,
        }
        true
    }

    fn line(&self, row: usize, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let (at, colors) = (*self.visible.get(row)?, colors(cx));
        let line = &self.lines[at];
        let is_folded = self.folded.contains(&at);
        let (text, color): (SharedString, _) = match &line.value {
            JsonValue::Text(text) => {
                let short: String = text.chars().take(LONGEST).collect();
                (format!("\"{}\"", short.replace(['\n', '\r', '\t'], " ")).into(), colors.success)
            }
            JsonValue::Number(number) => (number.clone().into(), colors.accent_text),
            JsonValue::Word(word) => ((*word).into(), colors.danger),
            JsonValue::List(count) => (format!("[ {} ]", values(*count)).into(), colors.muted),
            JsonValue::Object(count) => (format!("{{ {} }}", values(*count)).into(), colors.muted),
        };
        let name = line.name.as_ref().map(|name| SharedString::from(format!("{name}:")));
        let words = format!("{} {text}", name.clone().unwrap_or_default());
        let row = div()
            .id(("preview-line", at))
            .role(Role::TreeItem)
            .aria_label(words)
            .aria_level(line.depth + 1)
            .aria_selected(row == self.now)
            .when(line.inside > 0, |row| row.aria_expanded(!is_folded))
            .h(px(ROW))
            .w_full()
            .pl(px(line.depth as f32 * STEP_IN))
            .pr(px(20.))
            .flex()
            .items_center()
            .gap(px(6.))
            .rounded(px(6.))
            .whitespace_nowrap()
            .when(row == self.now, |row| row.bg(colors.selected))
            .on_click(cx.listener(move |this, _, _, cx| {
                // Only what can fold does something more than being chosen.
                this.fold(row, None, cx);
            }))
            .child(div().size(px(16.)).flex_none().when(line.inside > 0, |place| {
                let sign = if is_folded { "chevron-right" } else { "chevron-down" };
                place.cursor_pointer().child(icon(sign, px(16.)).text_color(colors.muted))
            }))
            .children(name)
            .child(div().min_w_0().truncate().text_color(color).child(text));
        Some(row)
    }
}

/// Such as "3 values".
pub fn values(count: usize) -> String {
    if count == 1 { t("preview.one_value").into() } else { t_with("preview.values", number(count)) }
}

impl Render for TreeView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
            range.filter_map(|row| this.line(row, cx)).collect::<Vec<_>>()
        });
        div()
            .id("preview-tree")
            .debug_selector(|| "preview-tree".into())
            .role(Role::Tree)
            .aria_label(t("preview.tree"))
            .relative()
            .size_full()
            .px(px(SIDE))
            .font_family(MONO)
            .text_size(px(sizes(cx).text))
            .child(uniform_list("preview-lines", self.visible.len(), rows).size_full().track_scroll(&self.scroll))
            .child(div().absolute().inset_0().child(Scrollbar::vertical(&self.scroll)))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/preview/tree.rs"]
mod tests;
