//! Lets the user change a menu: a list of its entries, and beside each what can be done with it.

use backend_core::settings::MenuEdit;
use gpui::{
    AnyElement, App, AppContext, Context, Entity, Focusable, InteractiveElement, IntoElement, ParentElement, Pixels,
    Point, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, anchored, deferred, div, px,
};
use gpui_component::input::{Input, InputEvent, InputState};

use super::{
    edit::{can_move, edited, parts},
    layer::{self, MenuLayer},
    open::Beside,
    rows::{Menu, Row},
};
use crate::{
    app::{Backend, Run, change_settings},
    ui::{
        text::{t, t_with},
        theme::{colors, letters, shadow, sizes},
    },
};

/// The row at the end of each menu that opens the editor.
const EDIT: &str = "menus.edit";
const RESET: &str = "menus.edit.reset";
/// The commands beside an entry start with these.
const SHOW: usize = 0;
const PIN: usize = 1;
const UP: usize = 2;
const DOWN: usize = 3;
const RENAME: usize = 4;

/// Where the menu is that the user changes. The layer has its entries.
#[derive(Clone)]
pub struct Editing {
    pub corner: Point<Pixels>,
    pub run: Run,
}

/// The box for a new name.
pub struct Naming {
    input: Entity<InputState>,
    editing: Editing,
    id: SharedString,
    _events: [Subscription; 2],
}

/// One change of one entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Show(bool),
    Pin(bool),
    Move { is_down: bool },
}

/// The last rows of every menu that can be changed. When everything is hidden, one click brings it back.
pub fn ending(menu: &mut Menu, editing: Editing) {
    let edit = row_that("gear", EDIT, editing.clone(), |layer, editing, window, cx| {
        layer.edit(editing, None, window, cx);
    });
    if menu.is_empty() {
        menu.groups.push(vec![reset(editing)]);
    }
    match menu.groups.last_mut() {
        Some(last) => last.push(edit),
        None => menu.groups.push(vec![edit]),
    }
}

fn reset(editing: Editing) -> Row {
    row_that("undo", RESET, editing, |layer, editing, window, cx| {
        let kind = layer.plain.kind.clone();
        change_settings(|settings| settings.set_menu(MenuEdit { kind, ..MenuEdit::default() }), cx);
        layer.show_edited(editing, window, cx);
    })
}

/// A row that goes on in the layer, after the menu has closed.
fn row_that(
    icon: &'static str,
    label: &'static str,
    editing: Editing,
    work: impl Fn(&mut MenuLayer, Editing, &mut Window, &mut Context<MenuLayer>) + 'static,
) -> Row {
    Row::run(icon, label, move |window, cx| {
        let editing = editing.clone();
        layer::with(window, cx, |layer, window, cx| work(layer, editing, window, cx));
    })
}

/// All entries, with a tick at those that are shown.
fn editor(editing: &Editing, edit: &MenuEdit, shown: &Menu) -> Menu {
    let row = |row: &Row| {
        let mut commands = vec![vec![
            step(editing, row, Step::Show(edit.is_hidden(row.id())), "eye", "menus.edit.show")
                .checked(!edit.is_hidden(row.id())),
            step(editing, row, Step::Pin(!edit.is_pinned(row.id())), "pin", "menus.edit.pin")
                .checked(edit.is_pinned(row.id())),
            step(editing, row, Step::Move { is_down: false }, "up", "menus.move_up"),
            step(editing, row, Step::Move { is_down: true }, "down", "menus.move_down"),
            rename_row(editing, row),
        ]];
        let commands_now = &mut commands[0];
        // What is a button is at the top already.
        let is_tile = shown.tiles.iter().any(|tile| tile.id() == row.id());
        commands_now[PIN].blocked = is_tile.then_some("");
        for (at, is_down) in [(UP, false), (DOWN, true)] {
            commands_now[at].blocked = (!can_move(shown, edit, row.id(), is_down)).then_some("");
        }
        let name = row.name.clone().unwrap_or_else(|| t(row.label).into());
        Row {
            id: Some(row.id().to_owned().into()),
            picture: row.picture.clone(),
            icon: row.icon,
            name: Some(name),
            ..Row::sub("", "menus.edit.entry", Menu::new(commands)).checked(!edit.is_hidden(row.id()))
        }
    };
    let title = Row { name: Some(words(&edit.kind).into()), ..Row::note("menus.edit.title") };
    let mut groups = vec![vec![title], shown.tiles.iter().map(row).collect()];
    groups.extend(shown.groups.iter().map(|group| group.iter().map(row).collect()));
    let is_plain = *edit == MenuEdit { kind: edit.kind.clone(), ..MenuEdit::default() };
    let reset = Row { blocked: is_plain.then_some(""), ..reset(editing.clone()) };
    let done = row_that("check", "menus.edit.done", editing.clone(), MenuLayer::show_edited);
    groups.push(vec![reset, done]);
    Menu::new(groups)
}

fn step(editing: &Editing, row: &Row, step: Step, icon: &'static str, label: &'static str) -> Row {
    let id = row.id().to_owned();
    row_that(icon, label, editing.clone(), move |layer, editing, window, cx| {
        layer.change_entry(editing, &id, step, window, cx);
    })
}

fn rename_row(editing: &Editing, row: &Row) -> Row {
    let id = SharedString::from(row.id().to_owned());
    let name = row.name.clone().unwrap_or_else(|| t(row.label).into());
    row_that("edit", "menus.edit.rename", editing.clone(), move |layer, editing, window, cx| {
        layer.start_naming(editing, id.clone(), name.clone(), window, cx);
    })
}

/// Which files the changes are for.
fn words(kind: &str) -> String {
    match kind {
        "folder" => t("menus.edit.for.folders").into(),
        "background" => t("menus.edit.for.background").into(),
        "bin" => t("menus.edit.for.bin").into(),
        "deleted" => t("menus.edit.for.deleted").into(),
        "several" => t("menus.edit.for.several").into(),
        "file" => t("menus.edit.for.no_ending").into(),
        ending => t_with("menus.edit.for.ending", ending),
    }
}

impl MenuLayer {
    fn changes(&self, cx: &App) -> MenuEdit {
        Backend::engine(cx).settings.read(|settings| settings.menu(&self.plain.kind))
    }

    /// Opens the editor. `at` is the entry and the command that have the keyboard.
    pub(super) fn edit(
        &mut self,
        editing: Editing,
        at: Option<(&str, usize)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let edit = self.changes(cx);
        let shown = edited(&self.plain.menu, &edit, true, &|_| true);
        let menu = editor(&editing, &edit, &shown);
        let lit = at.and_then(|(id, command)| Some((menu.all().position(|row| row.id() == id)?, command)));
        self.open(menu, editing.corner, editing.run, window, cx);
        if let (Some(open), Some((row, command))) = (&mut self.open, lit) {
            open.at = Some(row);
            open.beside = Some(Beside { at: Some(command), has_keyboard: true, ..Beside::new(row) });
        }
    }

    /// Opens the menu again as it is now.
    pub(super) fn show_edited(&mut self, editing: Editing, window: &mut Window, cx: &mut Context<Self>) {
        let edit = self.changes(cx);
        let mut menu = edited(&self.plain.menu, &edit, false, &|_| false);
        ending(&mut menu, editing.clone());
        self.open(menu, editing.corner, editing.run, window, cx);
    }

    fn change_entry(&mut self, editing: Editing, id: &str, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        let mut edit = self.changes(cx);
        let command = match step {
            Step::Show(is_shown) => {
                edit.show(id, is_shown);
                SHOW
            }
            Step::Pin(is_pinned) => {
                edit.pin(id, is_pinned);
                PIN
            }
            Step::Move { is_down } => {
                let shown = edited(&self.plain.menu, &edit, true, &|_| true);
                edit.shift(parts(&shown, &edit), id, is_down);
                if is_down { DOWN } else { UP }
            }
        };
        change_settings(|settings| settings.set_menu(edit), cx);
        self.edit(editing, Some((id, command)), window, cx);
    }

    fn start_naming(
        &mut self,
        editing: Editing,
        id: SharedString,
        name: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name));
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        let events = cx.subscribe_in(&input, window, |layer, input, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => layer.finish_naming(true, window, cx),
            // Another app has the keyboard for a while.
            InputEvent::Blur if input.read(cx).focus_handle(cx).is_focused(window) => {}
            InputEvent::Blur => {
                layer.naming = None;
                cx.notify();
            }
            InputEvent::Change | InputEvent::Focus => {}
        });
        let (this, focus) = (cx.weak_entity(), input.read(cx).focus_handle(cx));
        // The text box would keep Escape for itself.
        let escape = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key == "escape" && focus.is_focused(window) {
                cx.stop_propagation();
                // The window may be closing.
                let _ = this.update(cx, |layer, cx| layer.finish_naming(false, window, cx));
            }
        });
        self.naming = Some(Naming { input, editing, id, _events: [events, escape] });
        cx.notify();
    }

    /// Goes back to the editor, with the new name or without.
    fn finish_naming(&mut self, is_kept: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(naming) = self.naming.take() else { return };
        if is_kept {
            let name = naming.input.read(cx).value();
            let mut edit = self.changes(cx);
            // The name it has anyway is no change.
            let is_own = own_name(&self.plain.menu, &naming.id).is_some_and(|own| own == name);
            edit.rename(&naming.id, if is_own { "" } else { &name });
            change_settings(|settings| settings.set_menu(edit), cx);
        }
        self.edit(naming.editing, Some((&naming.id, RENAME)), window, cx);
    }

    /// The box for the new name, where the menu was.
    pub(super) fn naming_box(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let naming = self.naming.as_ref()?;
        let colors = colors(cx);
        let hint = div().text_size(letters(12.5, cx)).text_color(colors.muted).child(t("menus.edit.rename.hint"));
        let sheet = div()
            .id("menu-naming")
            .role(Role::Dialog)
            .aria_label(t("menus.edit.rename"))
            .w(px(300.))
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .rounded(px(16.))
            .bg(colors.panel)
            .shadow(shadow(true, cx))
            .text_color(colors.text)
            .text_size(px(sizes(cx).text))
            .occlude()
            .child(Input::new(&naming.input).aria_label(t("menus.edit.rename")))
            .child(hint);
        let place = anchored().position(naming.editing.corner).snap_to_window().child(sheet);
        Some(deferred(place).with_priority(1).into_any_element())
    }
}

/// What an entry is called without the user's change.
fn own_name(plain: &Menu, id: &str) -> Option<SharedString> {
    let row = plain.all().find(|row| row.id() == id)?;
    Some(row.name.clone().unwrap_or_else(|| t(row.label).into()))
}

#[cfg(test)]
#[path = "../../tests/unit/menus/editor.rs"]
mod tests;
