//! Folders that are open in the list itself, and everything below a folder in one list.

use std::path::Path;

use backend_core::{navigation::Place, settings::ViewAs};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, Modifiers, MouseButton, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};

use super::{
    FolderView,
    draw::items::{FRAME, Frame},
    sizes::{GAP, SIDE},
};
use crate::ui::{icons::icon, text::t, touch};

/// How much further right the items inside a folder are.
const STEP: f32 = 22.;
/// Deeper folders are drawn no further right than this, in parts of the room for names.
const DEEPEST: f32 = 0.5;
/// The arrow before the icon of a folder. It lies in the empty edge of the row.
const ARROW: f32 = 14.;
/// The row under the pointer, for its arrow.
const ROW: &str = "row";
/// The part of the room that the name has when its folder is beside it.
const NAME_PART: f32 = 0.6;

impl FolderView {
    /// Only the list has the room to show what is inside what.
    fn can_open_in_place(&self, item: usize) -> bool {
        let is_list = self.view_as == ViewAs::Rows && !self.look.is_flat && matches!(self.place, Place::Folder(_));
        is_list && self.is_folder(item)
    }

    /// As the user wants it. The rows follow a moment later.
    pub(super) fn is_open_in_place(&self, item: usize) -> bool {
        let (folder, name) = (self.rows.below.folder(item), self.rows.items[item].name.as_str());
        let is_it = |open: &Path| open.parent() == Some(folder) && open.file_name().is_some_and(|other| other == name);
        self.is_folder(item) && self.look.open.iter().any(|open| is_it(open))
    }

    /// In the open folder itself, and not in one inside it.
    pub(super) fn is_at_top(&self, item: usize) -> bool {
        self.rows.below.folder(item) == Path::new("")
    }

    /// Shows what is in this folder below its row, or hides it again with everything that is open inside.
    pub(super) fn toggle_in_place(&mut self, item: usize, cx: &mut Context<Self>) {
        if !self.can_open_in_place(item) {
            return;
        }
        let folder = self.rows.below.folder(item).join(&self.rows.items[item].name);
        if self.is_open_in_place(item) {
            self.look.open.retain(|open| !open.starts_with(&folder));
        } else if !self.look.open.contains(&folder) {
            self.look.open.push(folder);
        }
        self.look_below(cx);
    }

    /// The list stays where it is.
    fn look_below(&mut self, cx: &mut Context<Self>) {
        self.look_again(cx);
        self.look_changed = false;
    }

    /// Everything below this folder in one list, or only the folder itself.
    pub(super) fn toggle_flat(&mut self, cx: &mut Context<Self>) {
        if matches!(self.place, Place::Folder(_)) {
            self.look.is_flat = !self.look.is_flat;
            self.look.open.clear();
            self.look_again(cx);
        }
    }

    /// Other views than the list have no place for open folders.
    pub(super) fn close_in_place(&mut self, cx: &mut Context<Self>) {
        if self.view_as != ViewAs::Rows && !self.look.open.is_empty() {
            self.look.open.clear();
            self.look_below(cx);
        }
    }

    /// Right opens a folder and then goes into it. Left closes it, or goes to the folder around the item.
    /// False when the key means something else here.
    pub(super) fn key_in_place(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        if self.view_as != ViewAs::Rows || !matches!(key, "left" | "right") {
            return false;
        }
        let visible = &self.rows.visible;
        let Some(row) = self.selection.focused_row(visible) else { return false };
        let depth = |row: usize| visible.get(row).map_or(0, |&item| self.rows.below.depth(item));
        let (item, own) = (visible[row], depth(row));
        let goal = match (key, self.is_open_in_place(item)) {
            ("right", true) => Some(row + 1).filter(|&next| depth(next) > own),
            ("left", false) => (0..row).rev().find(|&above| depth(above) < own),
            _ => {
                self.toggle_in_place(item, cx);
                None
            }
        };
        if let Some(goal) = goal {
            self.go_to(goal, Modifiers::default());
        }
        true
    }

    /// How much further right this row begins.
    pub(super) fn indent(&self, item: usize) -> f32 {
        if self.look.open.is_empty() && self.rows.below.open.is_empty() {
            return 0.;
        }
        (self.rows.below.depth(item) as f32 * STEP).min(self.name_width() * DEEPEST)
    }

    /// The arrow of a folder. It is there while the folder is open, at the pointer and at the keyboard.
    pub(super) fn chevron(&self, row: usize, frame: &Frame, cx: &mut Context<Self>) -> Option<AnyElement> {
        let item = self.rows.visible[row];
        if !self.can_open_in_place(item) {
            return None;
        }
        let is_open = self.is_open_in_place(item);
        let (sign, label) =
            if is_open { ("chevron-down", "files.close_in_place") } else { ("chevron-right", "files.open_in_place") };
        let arrow = div()
            .id(("open", item))
            .role(Role::Button)
            .aria_label(t(label))
            .aria_expanded(is_open)
            .absolute()
            .left(px(SIDE - FRAME + self.indent(item) - ARROW))
            .top_0()
            .w(px(ARROW))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_color(frame.colors.muted)
            // A finger is nowhere before it touches.
            .when(!is_open && frame.focused != Some(row) && !touch::is_on(), |arrow| {
                arrow.invisible().group_hover(ROW, |arrow| arrow.visible())
            })
            // Not a click on the row.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, window, cx| {
                this.focus(window, cx);
                // Other rows may have come since the arrow was drawn.
                if this.rows.items.get(item).is_some() {
                    this.toggle_in_place(item, cx);
                }
            }))
            .child(icon(sign, px(ARROW)));
        Some(arrow.into_any_element())
    }

    /// The folder an item is in, when everything below is shown and it is not the open folder.
    pub(super) fn folder_below(&self, item: usize) -> Option<&Path> {
        (self.rows.below.is_flat && !self.is_at_top(item)).then(|| self.rows.below.folder(item))
    }

    /// The name, and beside it the folder it is in when that is not the open one.
    pub(super) fn name_and_folder(
        &self,
        item: usize,
        name: SharedString,
        width: f32,
        frame: &Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(folder) = self.folder_below(item) else { return self.name(item, name, width, frame, cx) };
        let own = ((width - GAP) * NAME_PART).round();
        let folder = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_ellipsis_middle()
            .text_size(px(self.text - 1.))
            .text_color(frame.colors.muted)
            .child(folder.display().to_string());
        div()
            .w(px(width))
            .flex()
            .items_center()
            .gap(px(GAP))
            .child(div().w(px(own)).flex_none().child(self.name(item, name, own, frame, cx)))
            .child(folder)
            .into_any_element()
    }

    /// Says when something below is missing.
    pub(super) fn below_note(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let below = &self.rows.below;
        match (below.is_cut, below.unread) {
            (true, _) => Some(self.note("files.cut_short", cx)),
            (_, 0) => None,
            _ => Some(self.note("files.unread", cx)),
        }
    }
}
