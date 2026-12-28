//! The open folder is a sheet, and the folders above it are the sheets behind it.
//!
//! Scrolling up over the sheets behind slides them apart, so that each shows its folders.

use std::collections::HashMap;

use backend_core::{
    actions::Focus,
    items::ItemPath,
    navigation::{Place, address_parts},
};
use backend_engine::drives::Inside;
use gpui::{App, Bounds, Context, Pixels, ScrollHandle, Task, Window, point, px, size};

use super::MainWindow;
use crate::{
    app::Backend,
    ui::{motion::Slide, theme::sizes, touch},
};

/// The height of the title bar.
pub const TOP: f32 = 54.;
/// In a narrower window the sidebar is only icons, and one sheet lies behind.
const SMALL: f32 = 900.;
/// A sheet behind is this much narrower on each side than the one before it.
pub const INSET: f32 = 14.;
/// Without its folders, an opened sheet needs this much.
const AROUND: f32 = 54.;
/// The open folder keeps at least this part of the height.
const FRONT: f32 = 0.42;
/// A longer line shows its first folder and its last two.
const LONGEST: usize = 4;

/// What a sheet behind shows of itself.
pub fn strip() -> f32 {
    touch::target(36.)
}

/// Where the parts of the window are, from its size alone.
pub struct Layout {
    pub is_small: bool,
    /// All sheets.
    pub sheets: Bounds<Pixels>,
}

impl Layout {
    pub fn of(window: &Window, cx: &App) -> Self {
        let all = window.viewport_size();
        let is_small = all.width < px(SMALL);
        let (left, right, bottom) = if is_small { (64., 12., 12.) } else { (24. + sizes(cx).sidebar, 16., 14.) };
        let top = TOP + 6.;
        let room = size(all.width - px(left + right), all.height - px(top + bottom));
        Self { is_small, sheets: Bounds::new(point(px(left), px(top)), room) }
    }
}

/// The sheets behind, slid apart.
#[derive(Default)]
pub struct Fan {
    /// From 0, closed, to 1.
    pub open: Slide,
    /// The folders of each sheet, or the code of why they cannot be read.
    pub lists: HashMap<ItemPath, Result<Inside, &'static str>>,
    /// Dropping them stops the loading.
    loads: Vec<Task<()>>,
    pub scrolls: [ScrollHandle; 2],
}

/// What the sheets behind say, the farthest first. Each is a line of folders, one inside the other.
fn lines(place: &Place, is_small: bool) -> Vec<Vec<ItemPath>> {
    let Place::Folder(folder) = place else { return Vec::new() };
    let mut above: Vec<ItemPath> = address_parts(folder).into_iter().map(|part| part.folder).collect();
    above.pop();
    let nearest = if is_small || above.len() < 2 { None } else { above.pop().map(|nearest| vec![nearest]) };
    [Some(above), nearest].into_iter().flatten().filter(|line| !line.is_empty()).collect()
}

/// How many folders after the first are left out of a long line.
pub fn left_out(names: &[String], room: f32) -> usize {
    // About the width of a letter, and of the arrow between two names.
    let width: f32 = names.iter().map(|name| name.chars().count() as f32 * 7.6 + 28.).sum();
    if names.len() > LONGEST || width > room { names.len().saturating_sub(3) } else { 0 }
}

impl MainWindow {
    pub(super) fn lines_behind(&self, is_small: bool) -> Vec<Vec<ItemPath>> {
        self.active_panes().map(|panes| lines(&panes.active().current().place, is_small)).unwrap_or_default()
    }

    /// Slides the sheets apart. Their folders are read now, and appear when they are there.
    pub(super) fn open_fan(&mut self, cx: &mut Context<Self>) {
        self.load_fan(cx);
        self.fan.open.go(1., cx);
        cx.notify();
    }

    pub(super) fn close_fan(&mut self, cx: &mut Context<Self>) {
        self.fan.loads.clear();
        if self.fan.open.end() != 0. {
            self.fan.open.go(0., cx);
            cx.notify();
        }
    }

    /// The same as scrolling over the sheets behind, for the keyboard.
    pub(super) fn toggle_fan(&mut self, window: &Window, cx: &mut Context<Self>) {
        let is_small = Layout::of(window, cx).is_small;
        if self.fan.open.end() > 0. {
            self.close_fan(cx);
        } else if !self.lines_behind(is_small).is_empty() {
            self.open_fan(cx);
        }
    }

    /// Whether the key was Escape and closed the sheets. While typing, Escape is for the text.
    pub(super) fn escapes_fan(&mut self, key: &str, focus: Focus, cx: &mut Context<Self>) -> bool {
        let closes = key == "escape" && self.fan.open.end() > 0. && focus != Focus::TextBox;
        if closes {
            self.close_fan(cx);
        }
        closes
    }

    pub(super) fn load_fan(&mut self, cx: &mut Context<Self>) {
        if !self.fan.loads.is_empty() {
            return;
        }
        let engine = Backend::engine(cx);
        let show_hidden = engine.settings.read(|settings| settings.show_hidden);
        let shown: Vec<ItemPath> = self.lines_behind(false).into_iter().filter_map(|mut line| line.pop()).collect();
        self.fan.lists.retain(|folder, _| shown.contains(folder));
        // Without a thread its sheet shows no folders.
        self.fan.loads = shown
            .into_iter()
            .filter_map(|folder| Some((engine.drives.folders_in(folder.clone(), show_hidden).ok()?, folder)))
            .map(|(load, folder)| {
                cx.spawn(async move |this, cx| {
                    let Some(inside) = load.next().await else { return };
                    // The window may be closed by now.
                    let _ = this.update(cx, |this, cx| {
                        this.fan.lists.insert(folder, inside);
                        cx.notify();
                    });
                })
            })
            .collect();
    }

    /// What the last folder of a sheet has in it, once it is read.
    pub(super) fn folders_on(&self, line: &[ItemPath]) -> Option<&Result<Inside, &'static str>> {
        self.fan.lists.get(line.last()?)
    }

    /// The tops of all sheets inside the area of the sheets, the front one last.
    pub(super) fn tops(&self, lines: &[Vec<ItemPath>], height: f32, cx: &App) -> Vec<f32> {
        let (open, row) = (self.fan.open.at(cx), sizes(cx).row);
        let room = height * (1. - FRONT) / lines.len().max(1) as f32;
        let mut tops = vec![0.];
        for line in lines {
            let folders = self.folders_on(line).map_or(3, |list| list.as_ref().map_or(1, |list| list.folders.len()));
            let full = (AROUND + folders.max(1) as f32 * row).min(room).max(strip());
            tops.push(tops.last().copied().unwrap_or_default() + strip() + (full - strip()) * open);
        }
        tops
    }

    /// Whether a scroll at this height is for the sheets behind, because it is over one whose
    /// folders cannot scroll any further that way.
    pub(super) fn is_over_sheet_behind(&self, y: Pixels, up: bool, layout: &Layout, cx: &App) -> bool {
        let lines = self.lines_behind(layout.is_small);
        let tops = self.tops(&lines, layout.sheets.size.height.into(), cx);
        let y = f32::from(y - layout.sheets.origin.y);
        let Some(sheet) = tops.windows(2).position(|pair| (pair[0]..pair[1]).contains(&y)) else { return false };
        let Some(scroll) = self.fan.scrolls.get(sheet) else { return false };
        // The names at the top are no list.
        if self.fan.open.end() < 1. || y < tops[sheet] + strip() {
            return true;
        }
        let (now, most) = (-scroll.offset().y, scroll.max_offset().y);
        if up { now <= px(0.) } else { now + px(1.) >= most }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/window/stack.rs"]
mod tests;
