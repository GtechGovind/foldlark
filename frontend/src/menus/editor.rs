//! Lets the user change a menu: a list of its entries, and beside each what can be done with it.

use backend_core::settings::MenuEdit;
use gpui::{App, Context, Pixels, Point, Window};

use super::{
    draw::name,
    edit::{can_move, edited, is_other, parts},
    items::WITH_OTHERS,
    layer::{self, MenuLayer},
    levels::{Levels, MORE, OTHERS},
    naming,
    open::Beside,
    others::OTHER,
    place::row_top,
    rows::{Menu, Row},
};
use crate::{
    app::{Backend, Run, change_settings},
    ui::text::{t, t_with},
};

/// The row at the end of each menu that opens the editor.
const EDIT: &str = "menus.edit";
const RESET: &str = "menus.edit.reset";
/// The commands beside an entry start with these.
const SHOW: usize = 0;
const PIN: usize = 1;
const LEVEL: usize = 2;
const UP: usize = 3;
const DOWN: usize = 4;
pub const RENAME: usize = 5;

/// Where the menu is that the user changes. The layer has its entries.
#[derive(Clone)]
pub struct Editing {
    pub corner: Point<Pixels>,
    pub run: Run,
}

/// One change of one entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Show(bool),
    Pin(bool),
    /// On the first level, or not.
    Raise(bool),
    Move {
        is_down: bool,
    },
}

/// The row that opens the editor. Every menu that can be changed has it.
pub fn change(editing: Editing) -> Row {
    row_that("gear", EDIT, editing, |layer, editing, window, cx| layer.edit(editing, None, window, cx))
}

pub fn reset(editing: Editing) -> Row {
    row_that("undo", RESET, editing, |layer, editing, window, cx| {
        let kind = layer.plain.kind.clone();
        change_settings(|settings| settings.set_menu(MenuEdit { kind, ..MenuEdit::default() }), cx);
        layer.show_edited(editing, window, cx);
    })
}

/// A row that goes on in the layer, after the menu has closed.
pub fn row_that(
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
fn editor(editing: &Editing, edit: &MenuEdit, shown: &Levels) -> Menu {
    let title = |label, name: Option<String>| Row { name: name.map(Into::into), ..Row::note(label) };
    let rows = |rows: &[Row], lower| rows.iter().map(|row| entry(editing, edit, shown, row, lower)).collect::<Vec<_>>();
    let mut groups =
        vec![vec![title("menus.edit.title", Some(words(&edit.kind)))], rows(&shown.first.tiles, Lower::No)];
    groups.extend(shown.first.groups.iter().map(|group| rows(group, Lower::No)));
    let more = rows(&shown.more.concat(), Lower::More);
    let others = rows(shown.others.as_deref().unwrap_or_default(), Lower::Others);
    for (label, rows) in [(MORE, more), (OTHERS, others)] {
        if !rows.is_empty() {
            groups.push([vec![title(label, None)], rows].concat());
        }
    }
    let is_plain = *edit == MenuEdit { kind: edit.kind.clone(), ..MenuEdit::default() };
    let reset = Row { blocked: is_plain.then_some(""), ..reset(editing.clone()) };
    let done = row_that("check", "menus.edit.done", editing.clone(), MenuLayer::show_edited);
    groups.push(vec![reset, done]);
    Menu::new(groups)
}

/// Whether an entry is below the first level, and where.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lower {
    No,
    More,
    Others,
}

/// One entry, and beside it what can be done with it.
fn entry(editing: &Editing, edit: &MenuEdit, shown: &Levels, row: &Row, lower: Lower) -> Row {
    let id = row.id();
    let (is_shown, is_pinned) = (!edit.is_hidden(id), edit.is_pinned(id));
    let level = match lower {
        Lower::No if is_other(id) || WITH_OTHERS.contains(&id) => "menus.edit.to_others",
        Lower::No => "menus.edit.to_more",
        _ => "menus.edit.to_first",
    };
    let free = |step, is_free: bool, icon, label| Row {
        blocked: (!is_free).then_some(""),
        ..self::step(editing, row, step, icon, label)
    };
    // What is a button is at the top already.
    let is_row = !shown.first.tiles.iter().any(|tile| tile.id() == id);
    let can_move = |is_down| can_move(&shown.first, edit, id, is_down);
    let commands = vec![
        step(editing, row, Step::Show(!is_shown), "eye", "menus.edit.show").checked(is_shown),
        free(Step::Pin(!is_pinned), is_row, "pin", "menus.edit.pin").checked(is_pinned),
        free(Step::Raise(lower != Lower::No), is_row && !is_pinned, "more", level),
        free(Step::Move { is_down: false }, can_move(false), "up", "menus.move_up"),
        free(Step::Move { is_down: true }, can_move(true), "down", "menus.move_down"),
        naming::row(editing, row),
    ];
    Row {
        id: Some(id.to_owned().into()),
        picture: row.picture.clone(),
        icon: row.icon,
        name: Some(name(row)),
        ..Row::sub("", "menus.edit.entry", Menu::new(vec![commands])).checked(is_shown)
    }
}

fn step(editing: &Editing, row: &Row, step: Step, icon: &'static str, label: &'static str) -> Row {
    let id = row.id().to_owned();
    row_that(icon, label, editing.clone(), move |layer, editing, window, cx| {
        layer.change_entry(editing, &id, step, window, cx);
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
    pub(super) fn changes(&self, cx: &App) -> MenuEdit {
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
        let shown = edited(&self.plain.levels, &edit, true, &|_| true);
        let menu = editor(&editing, &edit, &shown);
        let lit = at.and_then(|(id, command)| Some((menu.all().position(|row| row.id() == id)?, command)));
        self.open(menu, editing.corner, editing.run, window, cx);
        if let (Some(open), Some((row, command))) = (&mut self.open, lit) {
            open.at = Some(row);
            open.scroll.scroll_to_item(row_top(&open.menu, row).1);
            open.beside = Some(Beside { at: Some(command), has_keyboard: true, ..Beside::new(row) });
        }
    }

    /// Opens the menu again as it is now.
    pub(super) fn show_edited(&mut self, editing: Editing, window: &mut Window, cx: &mut Context<Self>) {
        self.close(window, cx);
        self.open_plain(editing.corner, editing.run, window, cx);
        // The editor came before all had answered, so they are asked again.
        if self.plain.is_waiting {
            self.plain.levels.others.iter_mut().for_each(|rows| rows.retain(|row| row.label != OTHER));
            self.ask_others(cx);
        }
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
            Step::Raise(is_first) => {
                edit.raise(id, is_first, self.plain.levels.first.all().any(|row| row.id() == id));
                LEVEL
            }
            Step::Move { is_down } => {
                let shown = edited(&self.plain.levels, &edit, true, &|_| true);
                edit.shift(parts(&shown.first, &edit), id, is_down);
                if is_down { DOWN } else { UP }
            }
        };
        change_settings(|settings| settings.set_menu(edit), cx);
        self.edit(editing, Some((id, command)), window, cx);
    }
}

#[cfg(test)]
#[path = "../../tests/unit/menus/editor.rs"]
mod tests;
