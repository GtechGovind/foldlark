//! Renaming in place: a text box where the name was.

use std::{cell::Cell, rc::Rc};

use backend_core::{
    items::ItemKind,
    navigation::{Place, is_remote},
    operations::{
        OperationError,
        names::{self, check_name, is_same_name, split_ending},
    },
};
use gpui::{
    Anchor, AnyElement, AppContext, Bounds, Context, Entity, Focusable, InteractiveElement, IntoElement, ParentElement,
    Pixels, Role, StatefulInteractiveElement, Styled, Subscription, Window, anchored, deferred, div, point,
    prelude::FluentBuilder, px,
};
use gpui_component::{
    ElementExt,
    input::{Input, InputEvent, InputState},
};

use crate::files::FolderView;
use crate::{
    app::{Command, FileWork},
    ui::{
        text::{t, t_with},
        theme::{colors, letters, small_shadow},
    },
};

/// How high the text box is.
const BOX: f32 = 28.;

pub struct Renaming {
    /// The item's position in the item list, so sorting cannot move the box to another file.
    pub item: usize,
    input: Entity<InputState>,
    problem: Option<Problem>,
    /// Where the box was drawn, for the problem below it.
    area: Rc<Cell<Bounds<Pixels>>>,
    /// A folder that was just made. Its name can be several folders, such as `a\b`.
    is_new: bool,
    /// The name an item was just made with. The list may still show one with this name that is gone by now.
    made: Option<String>,
    _events: [Subscription; 2],
}

struct Problem {
    text: String,
    /// Windows would refuse the name. Otherwise it can be tried, and the user is asked.
    is_final: bool,
}

impl FolderView {
    /// Puts the text box on a row, with the name selected but not its ending.
    pub(in crate::files) fn start_rename(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(&item) = self.rows.visible.get(row) else { return };
        if !matches!(self.place, Place::Folder(_) | Place::Photos | Place::List(_)) || self.is_read_only() {
            return;
        }
        let (name, kind) = (self.rows.items[item].name.clone(), self.rows.items[item].kind);
        let stem = split_ending(&name, kind).0.len();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name));
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.set_selected_range(0..stem, cx);
        });
        let events = cx.subscribe_in(&input, window, |this, input, event: &InputEvent, window, cx| match event {
            InputEvent::Change => this.check_new_name(cx),
            InputEvent::PressEnter { .. } => {
                if this.finish_rename(window, cx) {
                    this.focus(window, cx);
                }
            }
            // Scrolling the box away or using another app also reports a blur, but the box keeps the focus.
            InputEvent::Blur if input.read(cx).focus_handle(cx).is_focused(window) => {}
            InputEvent::Blur => this.end_rename(window, cx),
            InputEvent::Focus => {}
        });
        let (this, box_focus) = (cx.weak_entity(), input.read(cx).focus_handle(cx));
        // The window would use Tab to leave the box, and the box would keep Escape.
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if !box_focus.is_focused(window) {
                return;
            }
            let step = match event.keystroke.key.as_str() {
                "escape" => None,
                "tab" if event.keystroke.modifiers.shift => Some(-1),
                "tab" if !event.keystroke.modifiers.modified() => Some(1),
                _ => return,
            };
            cx.stop_propagation();
            // The pane may be closing.
            let _ = this.update(cx, |this, cx| this.leave_rename(step, window, cx));
        });
        self.renaming = Some(Renaming {
            item,
            input,
            problem: None,
            area: Rc::default(),
            is_new: false,
            made: None,
            _events: [events, keys],
        });
        self.reveal(row);
        cx.notify();
    }

    /// The item being renamed was just made, for this.
    pub(in crate::files) fn name_new(&mut self) {
        // Several folders at once are only made on the disk.
        let on_disk = self.rows.archive.is_none();
        let Some(item) = self.renaming.as_ref().map(|renaming| renaming.item) else { return };
        let on_disk = on_disk && self.path(item).is_some_and(|path| !is_remote(&path));
        if let Some(renaming) = &mut self.renaming {
            renaming.made = Some(self.rows.items[item].name.clone());
            renaming.is_new = on_disk && self.rows.items[item].kind == ItemKind::Folder;
        }
    }

    /// `None` gives up. A step saves and renames the item that many rows further down.
    fn leave_rename(&mut self, step: Option<isize>, window: &mut Window, cx: &mut Context<Self>) {
        let row = self.renaming.as_ref().and_then(|renaming| self.row_of(renaming.item));
        let Some(step) = step else {
            self.renaming = None;
            return self.focus(window, cx);
        };
        if !self.finish_rename(window, cx) {
            return;
        }
        match row.and_then(|row| row.checked_add_signed(step)).filter(|&row| row < self.rows.visible.len()) {
            Some(next) => {
                self.selection.click(&self.rows.visible, next);
                self.selection_changed(cx);
                self.start_rename(next, window, cx);
            }
            None => self.focus(window, cx),
        }
    }

    /// Asks for the new name and takes the box away. False when Windows would refuse it.
    fn finish_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(renaming) = &self.renaming else { return true };
        if renaming.problem.as_ref().is_some_and(|problem| problem.is_final) {
            return false;
        }
        let name = renaming.input.read(cx).value().to_string();
        let (item, is_nested) = (renaming.item, renaming.is_new && is_nested(&name));
        self.renaming = None;
        if let Some(path) = self.path(item).filter(|_| self.rows.items[item].name != name) {
            let work = match names::nested_names(&name) {
                Ok(names) if is_nested => FileWork::Nest { folder: path, names },
                _ => FileWork::Rename { item: path, name },
            };
            self.renamed = Some(item);
            self.ask(Command::Work(work), window, cx);
        }
        cx.notify();
        true
    }

    /// A click elsewhere saves, as in File Explorer. A name that cannot be used is dropped.
    pub(in crate::files) fn end_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.finish_rename(window, cx) {
            self.renaming = None;
            cx.notify();
        }
    }

    fn check_new_name(&mut self, cx: &mut Context<Self>) {
        let Some(renaming) = &mut self.renaming else { return };
        let name = renaming.input.read(cx).value();
        // In a tag or a collection, items of other folders may have this name.
        let folder = |position: usize| self.rows.bin.get(position).and_then(|item| item.path.parent());
        let is_taken = |(position, item): (usize, &backend_core::items::Item)| {
            position != renaming.item
                && is_same_name(&item.name, &name)
                && folder(position) == folder(renaming.item)
                && self.rows.below.folder(position) == self.rows.below.folder(renaming.item)
        };
        let checked = match renaming.is_new && is_nested(&name) {
            true => names::nested_names(&name).map(|_| ()),
            false => check_name(&name),
        };
        renaming.problem = match checked {
            Err(error) => Some(Problem { text: explain(&error), is_final: true }),
            Ok(()) if self.rows.items.iter().enumerate().any(is_taken) => {
                Some(Problem { text: t("files.name.taken").into(), is_final: false })
            }
            Ok(()) => None,
        };
        cx.notify();
    }

    /// The box follows its file. When the file is gone, so is the box, unless a new one of that name was just made.
    pub(in crate::files) fn rename_moved(
        &mut self,
        place: impl Fn(usize) -> Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let made = |name: &String| {
            (0..self.rows.items.len()).find(|item| self.is_at_top(*item) && self.rows.items[*item].name == *name)
        };
        let now = self
            .renaming
            .as_ref()
            .map(|renaming| place(renaming.item).or_else(|| renaming.made.as_ref().and_then(made)));
        if let (Some(renaming), Some(now)) = (&mut self.renaming, now) {
            match now {
                Some(item) => renaming.item = item,
                None => {
                    self.renaming = None;
                    self.focus(window, cx);
                }
            }
        }
    }

    pub(in crate::files) fn is_renamed(&self, item: usize) -> bool {
        self.renaming.as_ref().is_some_and(|renaming| renaming.item == item)
    }

    /// The text box for `item`, if that is the one being renamed.
    pub(in crate::files) fn rename_box(&self, item: usize, cx: &Context<Self>) -> Option<AnyElement> {
        let renaming = self.renaming.as_ref().filter(|renaming| renaming.item == item)?;
        let colors = colors(cx);
        let problem = renaming.problem.as_ref().map(|problem| {
            let text = div()
                .id("name-problem")
                .debug_selector(|| "name-problem".into())
                .role(Role::Alert)
                .aria_label(problem.text.clone())
                .max_w(px(360.))
                .px(px(10.))
                .py(px(6.))
                .rounded(px(10.))
                .bg(colors.panel)
                .shadow(small_shadow(cx))
                .text_size(letters(12.5, cx))
                .when(problem.is_final, |text| text.text_color(colors.danger))
                .child(problem.text.clone());
            // Below the whole row, or above it at the end of the window. The name can always be read.
            let row = if self.is_grid() { 0. } else { (self.row_step() - BOX).max(0.) / 2. };
            let place = anchored().attach(renaming.area.get(), Anchor::BottomLeft).offset(point(px(0.), px(row + 4.)));
            deferred(place.child(text))
        });
        let area = renaming.area.clone();
        let boxed = div()
            .id("rename")
            .debug_selector(|| "rename".into())
            .on_prepaint(move |bounds, _, _| area.set(bounds))
            .flex_1()
            .min_w_0()
            // The letters stay where they were.
            .mx(px(-7.))
            .px(px(6.))
            .rounded(px(7.))
            .border_1()
            .border_color(colors.accent)
            .bg(colors.panel)
            .flex()
            .flex_col()
            // Clicks in the box choose letters, not rows.
            .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
            .child(
                Input::new(&renaming.input)
                    .aria_label(t("files.rename"))
                    .appearance(false)
                    .h(px(BOX))
                    .px_0()
                    .text_size(px(if self.is_grid() { self.tile_text() } else { self.text + 0.5 })),
            )
            .children(problem);
        Some(boxed.into_any_element())
    }
}

/// Whether the name is a path of several folders.
fn is_nested(name: &str) -> bool {
    name.contains(['\\', '/'])
}

fn explain(error: &OperationError) -> String {
    match error {
        OperationError::EmptyName => t("files.name.empty").into(),
        OperationError::ForbiddenCharacter(letter) if *letter < ' ' => t("files.name.invisible").into(),
        OperationError::ForbiddenCharacter(letter) => t_with("files.name.forbidden", letter),
        OperationError::ReservedName => t("files.name.reserved").into(),
        OperationError::EndsWithDotOrSpace => t("files.name.dot_or_space").into(),
        OperationError::LeavesFolder => t("files.name.leaves_folder").into(),
        OperationError::NameTooLong => t("files.name.too_long").into(),
        _ => t("files.name.refused").into(),
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/files/input/rename.rs"]
mod tests;
