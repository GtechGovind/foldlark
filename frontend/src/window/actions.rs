//! Carries out every [`Command`] and every action.

use std::path::Path;

use backend_core::{
    actions::{ActionId, Focus, Needs, Situation},
    items::{Item, ItemKind, ItemPath},
    logs::{Job, events},
    navigation::{PaneError, Place, Side, Tabs, Tool},
    settings::{NewTab as NewTabShows, OpensIn},
};
use backend_engine::media::Wanted;
use gpui::{Anchor, Context, Pixels, Point, Window};
use gpui_component::{WindowExt, notification::Notification};

use super::{MainWindow, going::Step, opening, pane::Pane, words::blocked};
use crate::{
    app::{self, Backend, Command, FileWork},
    menus,
    preview::{self, is_shown_as_picture},
    settings, tools, transfers,
    ui::text::t,
};

/// All short messages share this, so the same text does not pile up.
struct Message;

impl MainWindow {
    /// Carries out what a screen asked for.
    pub fn run(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        match command {
            Command::Action(action) => self.run_action(action, window, cx),
            Command::Go(place) => {
                self.go_to(Step::To(place), window, cx);
                self.focus_pane(window, cx);
            }
            Command::GoInNewTab(place) => {
                self.open_behind(place, cx);
            }
            Command::GoAside(place) => match Backend::engine(cx).settings.read(|settings| settings.middle_click) {
                OpensIn::Tab => self.open_behind(place, cx),
                OpensIn::Window => opening::open_tabs(Tabs::new(place), None, None, cx),
            },
            Command::Reveal(item) => self.reveal(&item, window, cx),
            Command::Open(items) => self.open_items(items, false, window, cx),
            Command::OpenWith(item) => self.choose_app(item, window, cx),
            Command::Preview(item) => self.show_preview(item, window, cx),
            Command::CopyPath(item) => menus::copy_paths(&[item], cx),
            Command::OpenTerminal { folder, as_admin } => self.open_terminal(folder, as_admin, window, cx),
            Command::StartApp(id) => {
                Backend::engine(cx).home.started(&id);
                cx.open_url(&format!(r"shell:AppsFolder\{id}"));
            }
            Command::OpenSettingsPage(address) => cx.open_url(address),
            Command::Work(work) => self.work(work, window, cx),
            Command::Organise(what) => tools::organise(what, self.run.clone(), window, cx),
            Command::Pin(item) => self.pin(&item, window, cx),
            Command::Unpin(item) => self.unpin(&item, window, cx),
            Command::ShowMenu(position) => self.show_menu(position, window, cx),
            Command::EditSettingsFile => self.edit_settings(window, cx),
            Command::QuitFully => transfers::quit(window, cx),
            Command::Tell(key) => self.tell(key, window, cx),
        }
    }

    /// Runs an action when it is allowed now. Otherwise it says why not, unless that is plain to see.
    pub fn run_action(&mut self, id: ActionId, window: &mut Window, cx: &mut Context<Self>) {
        let action = id.action();
        let ask_clipboard = action.needs.contains(&Needs::Clipboard);
        if let Some(needs) = action.blocked_by(&self.situation(ask_clipboard, cx)) {
            use Needs::{Back, Forward, OneItem, Selection, Up};
            if !matches!(needs, Selection | OneItem | Back | Forward | Up) {
                self.tell(blocked(needs), window, cx);
            }
            return;
        }
        let job = Job::start(events::ACTION_RUN);
        if self.window_action(id, window, cx)
            || self.file_action(id, window, cx)
            || self.folder_action(id, window, cx)
            || self.active_pane().is_none_or(|pane| pane.shown_folder().is_none())
        {
            job.done(None);
        } else {
            job.failed("not_handled");
        }
    }

    /// Tabs, panes and places. False when it is not one of these.
    fn window_action(&mut self, id: ActionId, window: &mut Window, cx: &mut Context<Self>) -> bool {
        use ActionId::*;
        match id {
            ShowCommands => self.show_palette(window, cx),
            OpenSettings => self.show_settings(window, cx),
            ShowHelp => settings::show_help(window, cx),
            ShowDetails => app::change_settings(|settings| settings.show_details = !settings.show_details, cx),
            NewWindow => opening::open_tabs(Tabs::new(opening::start_place(cx)), None, None, cx),
            NewTab => {
                let same = Backend::engine(cx).settings.read(|settings| settings.new_tab) == NewTabShows::SameFolder;
                let here = self
                    .current()
                    .map(|(_, place)| place)
                    .filter(|place| same && !matches!(place, Place::Settings | Place::Tool(_)));
                self.open_tab(here.unwrap_or(Place::Home), window, cx);
            }
            CloseTab => self.with_active_tab(Self::close_tab, window, cx),
            NextTab => self.change_tab(|tabs| tabs.activate_next(), window, cx),
            PreviousTab => self.change_tab(|tabs| tabs.activate_previous(), window, cx),
            MoveTabLeft => self.shift_tab(-1, cx),
            MoveTabRight => self.shift_tab(1, cx),
            DuplicateTab => self.with_active_tab(Self::duplicate_tab, window, cx),
            PinTab => self.with_active_tab(Self::toggle_pin, window, cx),
            MoveTabToWindow => {
                self.with_active_tab(|this, tab, window, cx| this.pull_out(tab, None, window, cx), window, cx)
            }
            SplitPanes => self.toggle_split(window, cx),
            SwitchPane => self.switch_side(window, cx),
            GoBack => self.go_to(Step::Back, window, cx),
            GoForward => self.go_to(Step::Forward, window, cx),
            GoUp => self.go_to(Step::Up, window, cx),
            GoHome => self.go_to(Step::To(Place::Home), window, cx),
            OpenRecycleBin => self.go_to(Step::To(Place::RecycleBin), window, cx),
            EditAddress => self.edit_address(window, cx),
            Compare => self.compare(window, cx),
            SyncFolders => self.sync_folders(window, cx),
            FindDuplicates => {
                if let Some((_, Place::Folder(folder))) = self.current() {
                    self.go_to(Step::To(Place::Tool(Tool::Duplicates(folder))), window, cx);
                }
            }
            ShowUndoHistory => self.transfers.update(cx, |transfers, cx| transfers.show_history(window, cx)),
            _ => return false,
        }
        true
    }

    /// Everything done to the selected items. False when it is not one of these.
    fn file_action(&mut self, id: ActionId, window: &mut Window, cx: &mut Context<Self>) -> bool {
        use ActionId::*;
        let folder = match self.active_panes().map(|panes| &panes.active().current().place) {
            Some(Place::Folder(folder)) => Some(folder.clone()),
            _ => None,
        };
        // Reading the selection can be long work, so only for the actions that need it.
        let items = |this: &Self, cx: &Context<Self>| this.selected(cx);
        match (id, folder) {
            (Open, _) => self.open_items(items(self, cx), false, window, cx),
            (OpenInNewTab, _) => self.open_items(items(self, cx), true, window, cx),
            (OpenWith, _) => {
                if let Some(item) = items(self, cx).into_iter().next() {
                    self.choose_app(item, window, cx);
                }
            }
            (OpenTerminal | OpenTerminalAsAdmin, Some(folder)) => {
                self.open_terminal(folder, id == OpenTerminalAsAdmin, window, cx);
            }
            (ShowInExplorer, folder) => {
                if let Some(place) = items(self, cx).into_iter().next().or(folder) {
                    self.show_in_explorer(place, window, cx);
                }
            }
            (Preview, _) => self.toggle_preview(window, cx),
            (Pin, _) => {
                for item in items(self, cx) {
                    self.pin(&item, window, cx);
                }
            }
            (Cut | Copy, _) => self.put_on_clipboard(id == Cut, window, cx),
            (CopyPath, _) => menus::copy_paths(&items(self, cx), cx),
            (ShowProperties, folder) => {
                if let Some(item) = items(self, cx).into_iter().next().or(folder) {
                    menus::show_properties(item, self.run.clone(), window, cx);
                }
            }
            (Paste, Some(to)) => self.paste(to, window, cx),
            (Delete | DeleteForever, _) => {
                let work = FileWork::Delete { items: items(self, cx), forever: id == DeleteForever };
                self.work(work, window, cx);
            }
            (NewFolder, Some(inside)) => self.work(FileWork::NewFolder { inside }, window, cx),
            (NewFile, Some(inside)) => self.work(FileWork::NewFile { inside }, window, cx),
            (RestoreFromBin, _) => self.work(FileWork::Restore(items(self, cx)), window, cx),
            (EmptyRecycleBin, _) => self.work(FileWork::EmptyRecycleBin, window, cx),
            (Undo, _) => self.work(FileWork::Undo, window, cx),
            (Redo, _) => self.work(FileWork::Redo, window, cx),
            (CopyToOtherPane | MoveToOtherPane, _) => self.send_across(id == MoveToOtherPane, window, cx),
            _ => return false,
        }
        true
    }

    /// The two selected items, otherwise the folders of both sides.
    fn compare(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self.active_pane().and_then(Pane::shown_folder).and_then(|view| view.read(cx).two_selected());
        let tool = match selected {
            Some([(left, ItemKind::File), (right, ItemKind::File)]) => Tool::Files(left, right),
            Some([(left, ItemKind::Folder), (right, ItemKind::Folder)]) => Tool::Compare(left, right),
            Some(_) => return self.tell("window.not_alike", window, cx),
            None => match self.both_folders() {
                Some([left, right]) => Tool::Compare(left, right),
                None => return self.tell(blocked(Needs::Two), window, cx),
            },
        };
        self.go_to(Step::To(Place::Tool(tool)), window, cx);
    }

    fn sync_folders(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self.active_pane().and_then(Pane::shown_folder).and_then(|view| view.read(cx).two_selected());
        let folders = match selected {
            Some([(left, ItemKind::Folder), (right, ItemKind::Folder)]) => Some([left, right]),
            Some(_) => return self.tell("window.not_folders", window, cx),
            None => self.both_folders(),
        };
        match folders {
            Some([left, right]) => self.go_to(Step::To(Place::Tool(Tool::Sync(left, right))), window, cx),
            None => self.tell(blocked(Needs::Two), window, cx),
        }
    }

    /// The folders of both sides, the left one first.
    fn both_folders(&self) -> Option<[ItemPath; 2]> {
        let panes = self.active_panes()?;
        let folder = |side| match &panes.side(side)?.current().place {
            Place::Folder(folder) => Some(folder.clone()),
            _ => None,
        };
        Some([folder(Side::Left)?, folder(Side::Right)?])
    }

    pub(super) fn send_across(&mut self, moving: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panes) = self.active_panes() else { return };
        let target = if moving { panes.move_target() } else { panes.copy_target() };
        match target.cloned() {
            Ok(to) if moving => self.work(FileWork::Move { items: self.selected(cx), to }, window, cx),
            Ok(to) => self.work(FileWork::Copy { items: self.selected(cx), to }, window, cx),
            Err(PaneError::SameFolder) => self.tell("window.same_folder", window, cx),
            Err(PaneError::NotSplit) => self.tell(blocked(Needs::OtherPane), window, cx),
            Err(PaneError::NotAFolder) => self.tell(blocked(Needs::OtherFolder), window, cx),
        }
    }

    pub(super) fn work(&mut self, work: FileWork, window: &mut Window, cx: &mut Context<Self>) {
        self.transfers.update(cx, |transfers, cx| transfers.start(work, window, cx));
    }

    /// Settings has a tab of its own, and never more than one in a window.
    fn show_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.tabs.all().iter().find(|tab| tab.panes.active().current().place == Place::Settings);
        match open.map(|tab| tab.id()) {
            Some(tab) => self.choose_tab(tab, window, cx),
            None => self.open_tab(Place::Settings, window, cx),
        }
    }

    fn toggle_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.preview.read(cx).is_open() {
            self.preview.update(cx, |preview, cx| preview.hide(cx));
        } else if let Some(item) = self.selected(cx).into_iter().next() {
            self.show_preview(item, window, cx);
        }
    }

    /// With the pictures around it, when it is one of the open folder.
    pub(super) fn show_preview(&mut self, item: ItemPath, window: &mut Window, cx: &mut Context<Self>) {
        self.previewed = Some(item.clone());
        let fits =
            |item: &Item| item.kind == ItemKind::File && !item.cloud_only && is_shown_as_picture(Path::new(&item.name));
        let folder = self.active_pane().and_then(Pane::shown_folder).filter(|_| is_shown_as_picture(&item));
        let around = folder.map(|folder| folder.read(cx).around(preview::AROUND, fits)).unwrap_or_default();
        let around = if around.len() > 1 && around.iter().any(|(path, _)| *path == item) { around } else { Vec::new() };
        let small = |(path, item): (ItemPath, Item)| Wanted { id: 0, path, size: item.size, modified: item.modified };
        self.preview.update(cx, |preview, cx| {
            preview.show(item, window, cx);
            preview.show_around(around.into_iter().map(small).collect(), cx);
        });
    }

    pub(super) fn show_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let folder = match self.active_panes().map(|panes| &panes.active().current().place) {
            Some(Place::Folder(folder)) => Some(folder.clone()),
            _ => None,
        };
        let now = self.situation(true, cx);
        self.palette.update(cx, |palette, cx| palette.show(folder, now, window, cx));
    }

    fn show_menu(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(place) = self.active_panes().map(|panes| panes.active().current().place.clone()) else { return };
        let (items, now) = (self.selected(cx), self.situation(true, cx));
        let (shown, run) = (self.shown(cx), self.run.clone());
        menus::show(menus::Request { items, place, now, shown, position, run }, window, cx);
    }

    /// How the active folder is shown, for the check marks of the menus.
    pub(super) fn shown(&self, cx: &Context<Self>) -> menus::Shown {
        let view = self.active_pane().and_then(|pane| pane.shown_folder()).map(|folder| folder.read(cx).view());
        let (hidden, details) =
            Backend::engine(cx).settings.read(|settings| (settings.show_hidden, settings.show_details));
        view.map_or_else(Default::default, |view| menus::Shown {
            icons: view.icons,
            order: view.order,
            is_grouped: view.is_grouped,
            hidden,
            details,
        })
    }

    /// Full paths of what is selected in the active pane.
    pub(super) fn selected(&self, cx: &Context<Self>) -> Vec<ItemPath> {
        let folder = self.active_pane().and_then(|pane| pane.shown_folder());
        folder.map(|folder| folder.read(cx).selected()).unwrap_or_default()
    }

    /// What is true now. Asking the clipboard is a call to Windows, so only when it matters.
    pub(super) fn situation(&self, ask_clipboard: bool, cx: &Context<Self>) -> Situation {
        let (Some(panes), Some(pane)) = (self.active_panes(), self.active_pane()) else { return Situation::default() };
        let history = panes.active();
        let place = &history.current().place;
        let transfers = self.transfers.read(cx);
        Situation {
            selected: pane.facts(cx).selected,
            in_folder: matches!(place, Place::Folder(_)),
            in_list: matches!(place, Place::List(_)),
            in_recycle_bin: *place == Place::RecycleBin,
            can_paste: ask_clipboard && Backend::engine(cx).shell.can_paste(),
            can_go_back: history.can_go_back(),
            can_go_forward: history.can_go_forward(),
            can_go_up: history.can_go_up(),
            is_split: panes.is_split(),
            other_in_folder: panes.copy_target().is_ok(),
            can_undo: transfers.can_undo(),
            can_redo: transfers.can_redo(),
        }
    }

    /// What has the keyboard now.
    pub(super) fn focus_now(&self, window: &mut Window, cx: &mut Context<Self>) -> Focus {
        if window.has_focused_input(cx) {
            return Focus::TextBox;
        }
        let in_files = self
            .active_pane()
            .is_some_and(|pane| pane.shown_folder().is_some() && pane.focus.contains_focused(window, cx));
        if in_files { Focus::Files } else { Focus::Other }
    }

    /// A short message at the bottom. `key` is from `assets/languages`.
    pub(super) fn tell(&mut self, key: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let message = Notification::new().id1::<Message>(key).message(t(key)).placement(Anchor::BottomCenter);
        window.push_notification(message, cx);
    }
}
