//! What is done to many files at once: changing pictures, the user's own commands, and lists of files.

use backend_core::{
    actions::{ActionId, own::OwnCommand},
    items::{ItemPath, ListForm, ListRow, write_items},
    navigation::Place,
};
use backend_engine::media::is_picture;
use gpui::{AppContext, Context, Window};

use super::{MainWindow, pane::Pane};
use crate::{
    app::{Backend, FileWork},
    files::words::type_of,
    menus,
    tools::{OwnCommands, Pictures, RulesPage, Tool},
    ui::text::t,
};

const MB: u64 = 1024 * 1024;

impl MainWindow {
    /// False when it is not one of these.
    pub(super) fn many_action(&mut self, id: ActionId, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match id {
            ActionId::ChangePictures => {
                let mut items = self.selected(cx);
                items.retain(|item| is_picture(item));
                if items.is_empty() {
                    self.tell("tools.pictures.none", window, cx);
                } else {
                    let run = self.run.clone();
                    let page = cx.new(|cx| Pictures::new(items, run, cx));
                    self.show_tool(Tool::Pictures(page), window, cx);
                }
            }
            ActionId::SplitInto10Mb => self.split(10 * MB, window, cx),
            ActionId::SplitInto100Mb => self.split(100 * MB, window, cx),
            ActionId::SplitInto1Gb => self.split(1024 * MB, window, cx),
            // Many USB drives take no file of 4 GB or more.
            ActionId::SplitInto4Gb => self.split(4095 * MB, window, cx),
            ActionId::JoinParts => {
                if let Some(first) = self.only_one(window, cx) {
                    self.work(FileWork::Join(first), window, cx);
                }
            }
            ActionId::FolderRules => {
                let Some((_, Place::Folder(folder))) = self.current() else { return true };
                let run = self.run.clone();
                let page = cx.new(|cx| RulesPage::new(folder, run, window, cx));
                self.show_tool(Tool::Rules(page), window, cx);
            }
            ActionId::EditCommands => {
                let run = self.run.clone();
                let page = cx.new(|cx| OwnCommands::new(run, window, cx));
                self.show_tool(Tool::OwnCommands(page), window, cx);
            }
            ActionId::SaveListAsText => self.save_list(ListForm::Text, window, cx),
            ActionId::SaveListAsCsv => self.save_list(ListForm::Csv, window, cx),
            ActionId::SaveListAsJson => self.save_list(ListForm::Json, window, cx),
            ActionId::PrintList => self.print_list(window, cx),
            _ => return false,
        }
        true
    }

    fn split(&mut self, size: u64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(item) = self.only_one(window, cx) {
            self.work(FileWork::Split { item, size }, window, cx);
        }
    }

    /// The selected item, when there is no other. Otherwise the user hears that one is needed.
    fn only_one(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<ItemPath> {
        let mut items = self.selected(cx);
        let one = items.pop().filter(|_| items.is_empty());
        if one.is_none() {
            self.tell("tools.split.one", window, cx);
        }
        one
    }

    /// Runs a command of the user on what is selected.
    pub(super) fn run_own(&mut self, command: OwnCommand, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, Place::Folder(folder))) = self.current() else {
            return self.tell("window.blocked.not_in_folder", window, cx);
        };
        // The files lie under the page, so nothing may happen to them unseen.
        if self.tool().is_some() {
            return self.tell("tools.busy", window, cx);
        }
        let items = if command.needs_items() { self.selected(cx) } else { Vec::new() };
        if command.needs_items() && items.is_empty() {
            return self.tell("window.blocked.nothing_selected", window, cx);
        }
        let started = Backend::engine(cx).shell.run_own(command, items, folder);
        self.tell_failures(started, not_run, window, cx);
    }

    /// Writes a list of the selected items, or of all that are shown, into the open folder.
    fn save_list(&mut self, form: ListForm, window: &mut Window, cx: &mut Context<Self>) {
        self.with_list(
            form,
            move |this, inside, text, window, cx| {
                let folder = inside.file_name().map(|name| name.to_string_lossy().into_owned());
                let name = format!("{}.{}", folder.unwrap_or_else(|| t("tools.list.name").into()), form.ending());
                this.work(FileWork::Save { inside, name, content: text.into_bytes() }, window, cx);
            },
            window,
            cx,
        );
    }

    fn print_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.with_list(
            ListForm::Text,
            |this, folder, text, window, cx| {
                let text = format!("{}\r\n\r\n{text}", folder.display());
                let printed = Backend::engine(cx).shell.print_text(text);
                this.tell_failures(printed, menus::problem, window, cx);
            },
            window,
            cx,
        );
    }

    /// Hands the list and its folder to `done`. A long one is written while the window goes on.
    fn with_list(
        &mut self,
        form: ListForm,
        done: impl FnOnce(&mut Self, std::path::PathBuf, String, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some((_, Place::Folder(folder))), Some(view)) =
            (self.current(), self.active_pane().and_then(Pane::shown_folder))
        else {
            return;
        };
        if view.read(cx).facts().is_loading {
            return self.tell("tools.list.loading", window, cx);
        }
        let items = view.read(cx).listed();
        if items.is_empty() {
            return self.tell("tools.list.empty", window, cx);
        }
        let offset = Backend::engine(cx).files.clock_offset();
        let written = cx.background_spawn(async move {
            let rows: Vec<_> = items.iter().map(|(path, item)| ListRow { path, item, kind: type_of(item) }).collect();
            let heads = [
                t("tools.list.head.name"),
                t("tools.list.head.folder"),
                t("tools.list.head.type"),
                t("tools.list.head.size"),
                t("tools.list.head.changed"),
            ];
            write_items(form, &rows, heads, offset)
        });
        cx.spawn_in(window, async move |this, cx| {
            let text = written.await;
            // The window may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| done(this, folder, text, window, cx));
        })
        .detach();
    }
}

/// Why a command of the user did not start.
fn not_run(code: &str) -> &'static str {
    match code {
        "not_found" => "tools.own.error.not_found",
        "access_denied" => "tools.own.error.access_denied",
        "needs_admin" => "tools.own.error.needs_admin",
        "unsafe_name" => "tools.own.error.unsafe_name",
        "no_name" | "no_program" | "open_quote" | "items_not_alone" | "would_run_names" => "tools.own.error.broken",
        _ => "tools.own.error.failed",
    }
}
