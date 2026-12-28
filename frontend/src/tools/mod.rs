//! Tags, notes and collections on screen, and the pages that do one larger job with files.
//!
//! `cover` has the pages that lie over the open folder, `pages` those that are a place of their own.

mod archive;
mod changes;
mod checksums;
mod checksums_draw;
#[cfg(test)]
#[path = "../../tests/unit/tools/checksums.rs"]
mod checksums_tests;
mod compare;
mod compare_draw;
mod cover;
mod drives;
mod duplicates;
mod duplicates_draw;
mod import;
mod list_dialog;
mod menu;
mod note_dialog;
mod own_commands;
#[cfg(test)]
#[path = "../../tests/unit/tools/own_commands.rs"]
mod own_commands_tests;
mod page;
pub mod pages;
mod pictures;
#[cfg(test)]
#[path = "../../tests/unit/tools/pictures.rs"]
mod pictures_tests;
mod places;
mod presets;
pub mod properties;
mod rename;
mod rename_cards;
mod rename_draw;
mod rename_step;
#[cfg(test)]
#[path = "../../tests/unit/tools/rename.rs"]
mod rename_tests;
mod rename_text;
mod rows;
mod rules;
mod rules_draw;
#[cfg(test)]
#[path = "../../tests/unit/tools/rules.rs"]
mod rules_tests;
pub mod scan;
mod side;
mod space;
mod space_lists;
mod space_map;
#[cfg(test)]
#[path = "../../tests/unit/tools/split.rs"]
mod split_tests;
mod sync;
mod sync_draw;
mod tags;
#[cfg(test)]
#[path = "../../tests/unit/tools/tags.rs"]
mod tests;
pub mod versions;

use std::{io, sync::Arc};

use backend_core::organise::{LONGEST_NAME, List, ListId, ListKind, Listed, Organised, next_look};
use backend_engine::Running;
use gpui::{App, Global, Task, Window, div, prelude::*};
use gpui_component::WindowExt;

pub use archive::make_archive;
pub use checksums::Checksums;
pub use cover::CoverPage;
pub use menu::{add_to_menu, list_menu};
pub use own_commands::OwnCommands;
pub use page::message;
pub use pages::PanePage;
pub use pictures::Pictures;
pub use rename::BatchRename;
pub use rules::RulesPage;
pub use tags::{about, sign, signs, spoken};

use crate::{
    app::{Backend, Command, Organising, Run},
    transfers::{
        confirm::{WIDTH, body},
        parts::{question, sheet},
    },
    ui::{
        controls::text_button,
        text::{number, t, t_with},
        theme::colors,
    },
};

/// Everything the user added to files, the same for all windows.
struct Known {
    now: Arc<Organised>,
    _news: Task<()>,
}

impl Global for Known {}

/// Keeps [`now`] up to date. Every window calls it, and only the first call does something.
pub fn follow(cx: &mut App) {
    if cx.has_global::<Known>() {
        return;
    }
    let news = Backend::engine(cx).organise.watch();
    let news = cx.spawn(async move |cx| {
        while let Ok(now) = news.recv().await {
            cx.update(|cx| {
                cx.global_mut::<Known>().now = now;
                cx.refresh_windows();
            });
        }
    });
    cx.set_global(Known { now: Arc::default(), _news: news });
}

/// All tags, notes and collections. Empty until they were read.
pub fn now(cx: &App) -> Arc<Organised> {
    cx.try_global::<Known>().map(|known| known.now.clone()).unwrap_or_default()
}

/// Carries out what a screen asked for.
pub fn organise(what: Organising, run: Run, window: &mut Window, cx: &mut App) {
    let engine = Backend::engine(cx).organise;
    let now = now(cx);
    match what {
        Organising::Mark { items, list, on } => finish(engine.mark(items.to_vec(), list, on), run, window, cx),
        Organising::New { kind, items } => {
            let look = next_look(&now.lists);
            let list = List { id: ListId::NEW, kind, name: String::new(), look, search: None };
            list_dialog::open(list, items.to_vec(), window, cx);
        }
        Organising::SaveSearch(search) => {
            let name = search.words.chars().take(LONGEST_NAME).collect();
            let (kind, look) = (ListKind::Search, Default::default());
            let list = List { id: ListId::NEW, kind, name, look, search: Some(search) };
            list_dialog::open(list, Vec::new(), window, cx);
        }
        Organising::Change(list) => {
            if let Some(list) = now.list(list) {
                list_dialog::open(list.clone(), Vec::new(), window, cx);
            }
        }
        Organising::Remove(list) => match (now.list(list), now.items_of(list).count()) {
            (Some(list), items @ 1..) => ask_to_remove(list.clone(), items, run, window, cx),
            _ => finish(engine.remove_list(list), run, window, cx),
        },
        Organising::Note(item) => {
            let old = now.of(&item).map(|marks| marks.note.clone()).unwrap_or_default();
            note_dialog::open(item, &old, window, cx);
        }
    }
}

/// The items stay, but which ones they were cannot be brought back.
fn ask_to_remove(list: List, items: usize, run: Run, window: &mut Window, cx: &mut App) {
    let safe = cx.focus_handle();
    let focus = safe.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let title = t_with("tools.remove.ask", &list.name);
        let head = question("tag", colors(cx).accent_text, title.clone(), t_with("tools.remove.why", count(items)), cx);
        let no = text_button("tools-keep", t("tools.cancel"), false, cx)
            .track_focus(&safe)
            .debug_selector(|| "tools-keep".into())
            .on_click(|_, window, cx| window.close_dialog(cx));
        let (run, id) = (run.clone(), list.id);
        let yes = text_button("tools-remove", t("tools.remove"), true, cx)
            .debug_selector(|| "tools-remove".into())
            .on_click(move |_, window, cx| {
                window.close_dialog(cx);
                finish(Backend::engine(cx).organise.remove_list(id), run.clone(), window, cx);
            });
        sheet(dialog, WIDTH, 24., title, body(head, None::<gpui::Div>, [no, yes]), cx)
            .centered()
            // Enter must not be a yes by accident.
            .on_ok(|_, window, cx| {
                window.close_dialog(cx);
                false
            })
    });
    focus.focus(window, cx);
}

/// Waits for the end, and says it when nothing was saved.
fn finish(work: io::Result<Running<Result<(), &'static str>>>, run: Run, window: &mut Window, cx: &mut App) {
    window
        .spawn(cx, async move |cx| {
            let done = match work {
                Ok(work) => work.next().await.unwrap_or(Err("stopped")),
                Err(_) => Err("no_thread"),
            };
            if let Err(code) = done {
                // The window may be closed by now. Then nobody can be told.
                let _ = cx.update(|window, cx| run(Command::Tell(problem(code)), window, cx));
            }
        })
        .detach();
}

/// Why something was not saved, as a key of the language file.
fn problem(code: &str) -> &'static str {
    match code {
        "empty_name" => "tools.problem.empty_name",
        "name_too_long" => "tools.problem.name_too_long",
        "name_taken" => "tools.problem.name_taken",
        "on_a_server" => "menus.why.on_a_server",
        "in_archive" => "menus.why.in_archive",
        "note_too_long" => "tools.problem.note_too_long",
        "not_found" => "tools.problem.not_found",
        "disk_full" => "tools.problem.disk_full",
        _ => "tools.problem.not_saved",
    }
}

/// Such as "1 item".
pub fn count(items: usize) -> String {
    match items {
        1 => t("tools.items.one").into(),
        _ => t_with("tools.items.many", number(items)),
    }
}

/// The name of what a pane lists. A search that is not saved is called by its words.
pub fn name_of(list: &Listed, cx: &App) -> String {
    match list {
        Listed::Saved(id) => now(cx).list(*id).map_or_else(|| t("tools.list").into(), |list| list.name.clone()),
        Listed::Found(search) => search.words.clone(),
    }
}

pub fn icon_of_listed(list: &Listed) -> &'static str {
    match list {
        Listed::Saved(_) => "tag",
        Listed::Found(_) => "search",
    }
}

/// What a list without items says.
pub fn empty(list: &Listed, cx: &App) -> &'static str {
    let kind = match list {
        Listed::Saved(id) => now(cx).list(*id).map(|list| list.kind),
        Listed::Found(_) => Some(ListKind::Search),
    };
    match kind {
        Some(ListKind::Collection) => "tools.empty.collection",
        Some(ListKind::Search) => "tools.empty.search",
        Some(ListKind::Tag) | None => "tools.empty.tag",
    }
}

pub fn kind_name(kind: ListKind) -> &'static str {
    match kind {
        ListKind::Tag => "tools.kind.tag",
        ListKind::Collection => "tools.kind.collection",
        ListKind::Search => "tools.kind.search",
    }
}

/// A problem below the box it is about. A screen reader says it at once.
fn problem_line(text: &'static str, cx: &App) -> impl IntoElement + use<> {
    div().id("tools-problem").role(gpui::Role::Alert).aria_label(t(text)).text_color(colors(cx).danger).child(t(text))
}
