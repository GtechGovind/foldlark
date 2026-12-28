//! Actions of add-ons in the menu, and what they answer. The app says who speaks, so that no add-on can pose as it.

use std::{cell::Cell, rc::Rc, time::Duration};

use backend_core::{
    items::ItemPath,
    settings::{MOST_ITEMS, Manifest},
};
use backend_engine::{
    Running,
    extensions::{Outcome, STOPPED},
    menus::Target,
};
use gpui::{App, FutureExt, IntoElement, SharedString, Window, div, prelude::*, px};
use gpui_component::{WindowExt, button::Button, dialog::DialogId};

use super::rows::{Menu, Row};
use crate::{
    app::{Backend, Command, FileWork, Run},
    transfers::{
        self,
        confirm::{WIDTH, body},
        parts::{question, sheet, text},
    },
    ui::{
        controls::text_button,
        text::{t, t_with},
        theme::colors,
    },
};

/// An action that takes longer gets a dialog with a way to stop it.
const PATIENCE: Duration = Duration::from_millis(500);
/// How soon a press of "Stop" is seen.
const LOOK: Duration = Duration::from_millis(100);
/// New files that are named in the question.
const NAMED: usize = 8;

/// The row for all add-ons that have something to do with these items. Each is named above its actions.
pub fn row(target: &Target, is_folder: bool, run: &Run, cx: &App) -> Option<Row> {
    // The menu comes at once, also for very many items. No add-on takes so many.
    if target.items.is_empty() || target.items.len() > MOST_ITEMS {
        return None;
    }
    let names: Vec<_> =
        target.items.iter().map(|item| item.file_name().unwrap_or_default().to_string_lossy()).collect();
    let groups = Backend::engine(cx).settings.read(|settings| {
        let of_one = |add_on: &Manifest| {
            // Whether one of several is a folder is not known here. Then the engine says so.
            let items = || names.iter().map(|name| (&**name, is_folder && names.len() == 1));
            let mut rows: Vec<_> = add_on
                .actions
                .iter()
                .filter(|action| action.is_for(items()))
                .map(|action| {
                    let ask = Ask {
                        name: add_on.name.clone().into(),
                        add_on: add_on.id.clone(),
                        action: action.id.clone(),
                        items: target.items.clone(),
                        to: target.folder.clone(),
                        run: run.clone(),
                    };
                    let start = Row::run("shapes", "menus.add_on", move |window, cx| start(ask.clone(), window, cx));
                    Row { name: Some(action.name.clone().into()), ..start }
                })
                .collect();
            if !rows.is_empty() {
                rows.insert(0, Row { name: Some(add_on.name.clone().into()), ..Row::note("menus.add_on") });
            }
            rows
        };
        settings.extensions_on().map(of_one).collect()
    });
    let menu = Menu::new(groups);
    (!menu.is_empty()).then(|| Row::sub("shapes", "menus.add_ons", menu))
}

#[derive(Clone)]
struct Ask {
    name: SharedString,
    add_on: String,
    action: String,
    items: Vec<ItemPath>,
    /// Where new files go.
    to: ItemPath,
    run: Run,
}

fn start(ask: Ask, window: &mut Window, cx: &mut App) {
    let job = Backend::engine(cx).extensions.run(ask.add_on.clone(), ask.action.clone(), ask.items.clone());
    let Ok(job) = job else { return (ask.run)(Command::Tell("menus.problem.failed"), window, cx) };
    window
        .spawn(cx, async move |cx| {
            let waited = job.next().with_timeout(PATIENCE, cx.background_executor()).await;
            // An error below means that the window is closed. Then nobody waits for the answer.
            let answer = match waited {
                Ok(answer) => answer,
                Err(_) => {
                    let is_stopped = Rc::new(Cell::new(false));
                    let Ok(dialog) = cx.update(|window, cx| working(&ask.name, is_stopped.clone(), window, cx)) else {
                        return;
                    };
                    let answer = wait(&job, &is_stopped, cx).await;
                    if is_stopped.get() {
                        return;
                    }
                    let _ = cx.update(|window, cx| window.close_dialog_by_id(dialog, cx));
                    answer
                }
            };
            let _ = cx.update(|window, cx| match answer {
                Some(Ok(outcome)) => show(&ask, outcome, window, cx),
                // The app names it by itself when it switches an add-on off.
                Some(Err(STOPPED | "cancelled")) => {}
                Some(Err(code)) => {
                    say(t_with("menus.add_on.failed", &ask.name), problem(code).into(), "warning", window, cx);
                }
                None => (ask.run)(Command::Tell("menus.problem.failed"), window, cx),
            });
        })
        .detach();
}

/// Dropping the job afterwards stops the add-on.
async fn wait<T: Send + 'static>(
    job: &Running<T>,
    is_stopped: &Cell<bool>,
    cx: &gpui::AsyncWindowContext,
) -> Option<T> {
    while !is_stopped.get() {
        if let Ok(answer) = job.next().with_timeout(LOOK, cx.background_executor()).await {
            return answer;
        }
    }
    None
}

fn working(name: &str, is_stopped: Rc<Cell<bool>>, window: &mut Window, cx: &mut App) -> DialogId {
    let title = t_with("menus.add_on.working", name);
    let focus = cx.focus_handle();
    let button = focus.clone();
    let dialog = window.open_dialog(cx, move |dialog, _, cx| {
        let (by_button, by_enter, by_escape) = (is_stopped.clone(), is_stopped.clone(), is_stopped.clone());
        let stop = text_button("add-on-stop", t("menus.add_on.stop"), true, cx)
            .track_focus(&button)
            .debug_selector(|| "add-on-stop".into())
            .on_click(move |_, window, cx| {
                by_button.set(true);
                window.close_dialog(cx);
            });
        let why = t("menus.add_on.working.why").into();
        let head = question("shapes", colors(cx).accent_text, title.clone(), why, cx);
        sheet(dialog, WIDTH, 24., title.clone(), body(head, None::<gpui::Div>, [stop]), cx)
            .centered()
            .overlay_closable(false)
            .on_ok(move |_, _, _| {
                by_enter.set(true);
                true
            })
            .on_cancel(move |_, _, _| {
                by_escape.set(true);
                true
            })
    });
    focus.focus(window, cx);
    dialog
}

fn show(ask: &Ask, outcome: Outcome, window: &mut Window, cx: &mut App) {
    if !outcome.files.is_empty() {
        return save(ask, outcome, window, cx);
    }
    match outcome.tell {
        Some(words) => say(t_with("menus.add_on.says", &ask.name), words, "info", window, cx),
        None => (ask.run)(Command::Tell("menus.add_on.done"), window, cx),
    }
}

fn say(title: String, words: String, icon: &'static str, window: &mut Window, cx: &mut App) {
    let focus = cx.focus_handle();
    let button = focus.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let head = question(icon, colors(cx).accent_text, title.clone(), String::new(), cx);
        let close = closes("add-on-close", "menus.add_on.close", true, cx).track_focus(&button);
        sheet(dialog, WIDTH, 24., title.clone(), body(head, Some(quoted(&words)), [close]), cx).centered()
    });
    focus.focus(window, cx);
}

/// Asks before anything new appears in the folder of the user. Names that exist already are asked about later.
fn save(ask: &Ask, outcome: Outcome, window: &mut Window, cx: &mut App) {
    let mut lines: Vec<String> = outcome.tell.into_iter().collect();
    lines.extend(outcome.files.iter().take(NAMED).map(|file| transfers::name(file)));
    if outcome.files.len() > NAMED {
        lines.push(t_with("menus.add_on.more", outcome.files.len() - NAMED));
    }
    let (lines, title) = (lines.join("\n"), t_with("menus.add_on.saves", &ask.name));
    let work = Command::Work(FileWork::Copy { items: outcome.files, to: ask.to.clone() });
    let (run, safe) = (ask.run.clone(), cx.focus_handle());
    let focus = safe.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let head = question("file-plus", colors(cx).accent_text, title.clone(), String::new(), cx);
        let no = closes("add-on-no", "menus.add_on.save.no", false, cx).track_focus(&safe);
        let (run, work) = (run.clone(), work.clone());
        let yes = text_button("add-on-save", t("menus.add_on.save"), true, cx)
            .debug_selector(|| "add-on-save".into())
            .on_click(move |_, window, cx| {
                window.close_dialog(cx);
                let (run, work) = (run.clone(), work.clone());
                // After the dialog is gone, because the next one may take its place.
                window.defer(cx, move |window, cx| run(work, window, cx));
            });
        sheet(dialog, WIDTH, 24., title.clone(), body(head, Some(quoted(&lines)), [no, yes]), cx)
            .centered()
            .overlay_closable(false)
    });
    focus.focus(window, cx);
}

/// Words of an add-on. They may be long.
fn quoted(words: &str) -> impl IntoElement + use<> {
    let words = text("add-on-words", words.to_owned());
    div().id("add-on-quote").debug_selector(|| "add-on-quote".into()).max_h(px(300.)).overflow_y_scroll().child(words)
}

fn closes(id: &'static str, label: &'static str, is_main: bool, cx: &App) -> Button {
    text_button(id, t(label), is_main, cx)
        .debug_selector(move || id.into())
        .on_click(|_, window, cx| window.close_dialog(cx))
}

/// Why an action failed, as a key of the language file.
fn problem(code: &str) -> &'static str {
    t(match code {
        "addon_slow" => "menus.add_on.slow",
        "addon_broken" | "already_exists" => "menus.add_on.broken",
        "addon_failed" => "menus.add_on.refused",
        "addon_missing" => "menus.add_on.missing",
        "addon_too_new" => "menus.add_on.too_new",
        "addon_online" => "menus.add_on.online",
        "addon_no_folders" => "menus.add_on.no_folders",
        "addon_off" => "menus.add_on.off",
        other => return transfers::error(other),
    })
}

#[cfg(test)]
#[path = "../../tests/unit/menus/add_ons.rs"]
mod tests;
