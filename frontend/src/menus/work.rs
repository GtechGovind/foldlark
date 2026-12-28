//! Does what a row stands for, and tells the user when that fails.

use std::io;

use backend_core::items::ItemPath;
use backend_engine::{Running, menus::Target, shell::Verb};
use gpui::{App, ClipboardItem, Window};

use super::rows::Choice;
use crate::app::{Backend, Command, Run};

pub fn carry_out(choice: Choice, run: Run, window: &mut Window, cx: &mut App) {
    let shell = Backend::engine(cx).shell;
    match choice {
        // After the menu has closed and the keyboard is back where it was, like for a shortcut.
        Choice::Ask(command) => window.defer(cx, move |window, cx| run(command, window, cx)),
        Choice::Do(work) => window.defer(cx, move |window, cx| work(window, cx)),
        Choice::Verb(item, verb) => follow(Backend::engine(cx).menus.run_verb(item, verb), run, window, cx),
        Choice::ShowInExplorer(place) => follow(shell.show_in_explorer(place), run, window, cx),
        Choice::ChooseApp(file) => choose_app(file, run, window, cx),
        Choice::OpenWith(file, app) => follow(shell.open_with(file, app), run, window, cx),
        Choice::Other(target, choice) => {
            follow(Backend::engine(cx).menus.choose(Target::clone(&target), choice), run, window, cx);
        }
        Choice::SendTo(files, to) => follow(Backend::engine(cx).menus.send_to(files.to_vec(), to), run, window, cx),
        Choice::Nothing => {}
    }
}

/// Puts the full paths on the clipboard as text, one in each line.
pub fn copy_paths(items: &[ItemPath], cx: &mut App) {
    let lines: Vec<_> = items.iter().map(|item| item.to_string_lossy()).collect();
    cx.write_to_clipboard(ClipboardItem::new_string(lines.join("\r\n")));
}

/// Shows Windows' own pages about one item, with those of other programs.
pub fn show_windows_properties(item: ItemPath, run: Run, window: &mut Window, cx: &mut App) {
    follow(Backend::engine(cx).menus.run_verb(item, Verb::Properties), run, window, cx);
}

/// Opens `files` with the program they were dropped on.
pub fn give(files: Vec<ItemPath>, program: ItemPath, run: Run, window: &mut Window, cx: &mut App) {
    follow(Backend::engine(cx).menus.send_to(files, program), run, window, cx);
}

/// Shows Windows' own app chooser for `file`, and tells the user when that fails.
pub fn choose_app(file: ItemPath, run: Run, window: &mut Window, cx: &mut App) {
    follow(Backend::engine(cx).shell.choose_app(file), run, window, cx);
}

/// What to tell the user, as a key of the language file, for an error code of `Engine::shell`.
pub fn problem(code: &str) -> &'static str {
    match code {
        "not_found" => "menus.problem.not_found",
        "access_denied" => "menus.problem.access_denied",
        "no_app" => "menus.problem.no_app",
        "clipboard_busy" => "menus.problem.clipboard_busy",
        "no_network_path" => "menus.problem.no_network_path",
        "no_linux_path" => "menus.problem.no_linux_path",
        "no_web_path" => "menus.problem.no_web_path",
        "no_relative_path" => "menus.problem.no_relative_path",
        "changed" | "no_add_on" => "menus.problem.changed",
        "not_taken" => "menus.problem.not_taken",
        "plugin_missing" | "plugin_other_version" => "menus.problem.no_plugin",
        "plugin_broken" | "plugin_gave_up" | "plugin_too_slow" => "menus.problem.other_program",
        "nothing_selected" => "menus.problem.nothing_selected",
        "script_failed" => "menus.problem.script",
        "script_too_long" => "menus.problem.script_too_long",
        "script_too_many" => "menus.problem.script_too_many",
        "script_not_started" => "menus.problem.script_not_started",
        "in_archive" => "transfers.error.in_archive",
        "not_local" => "transfers.error.not_local",
        _ => "menus.problem.failed",
    }
}

/// Tells the user what went wrong. The work goes on when the menu is gone.
pub(super) fn follow(job: io::Result<Running<&'static str>>, run: Run, window: &mut Window, cx: &mut App) {
    window
        .spawn(cx, async move |cx| {
            let mut tell = |code: &str| {
                // The window may be closed by now. Then nobody can be told.
                let _ = cx.update(|window, cx| run(Command::Tell(problem(code)), window, cx));
            };
            let Ok(job) = job else { return tell("failed") };
            while let Some(code) = job.next().await {
                tell(code);
            }
        })
        .detach();
}
