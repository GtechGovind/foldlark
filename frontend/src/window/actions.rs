//! Carries out every [`Command`] and every action.

use std::path::Path;

use backend_core::{
    actions::{ActionId, Focus, Needs, Situation},
    items::{Item, ItemKind, ItemPath, PathStyle},
    logs::{Job, events},
    navigation::{PaneError, Place, Side, Tabs, Tool, is_remote},
    settings::{NewTab as NewTabShows, OpensIn},
};
use backend_engine::cloud::Keep;
use backend_engine::media::Wanted;
use gpui::{Anchor, AppContext, Context, Pixels, Point, SharedString, Window};
use gpui_component::{WindowExt, notification::Notification};

use super::{
    MainWindow,
    going::Step,
    opening,
    pane::Pane,
    servers, session,
    sidebar::rows::OPEN_PIN,
    words::{self, blocked},
};
use crate::{
    app::{self, Backend, Command, FileWork},
    files::choose_columns,
    menus,
    preview::{self, is_shown_as_picture},
    settings, sharing,
    tools::{self, CoverPage, properties, scan, versions},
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
            Command::ShowProperties(items) | Command::Share(items) if self.are_packed(&items, cx) => {
                self.tell(blocked(Needs::OnDisk), window, cx);
            }
            Command::ShowProperties(items) => self.show_properties(items, window, cx),
            Command::CheckForViruses(items) => {
                scan::show(items, self.run.clone(), window, cx);
            }
            Command::ShowVersions(item) => {
                versions::show(item, self.run.clone(), window, cx);
            }
            Command::Share(items) => sharing::share(items, window, cx),
            Command::CopyPath(item) => menus::copy_paths(&[item], cx),
            Command::CopyPathsAs(items, style) => self.copy_paths_as(items, style, window, cx),
            Command::OpenTerminal { folder, as_admin } => self.open_terminal(folder, as_admin, window, cx),
            Command::OpenServer { name, then } => self.open_server(name, then, window, cx),
            Command::EditServer(name) => servers::form::open(cx.weak_entity(), name.as_deref(), window, cx),
            Command::RemoveServer(name) => servers::ask::remove(cx.weak_entity(), name, window, cx),
            Command::StartApp(id) => {
                Backend::engine(cx).home.started(&id);
                cx.open_url(&format!(r"shell:AppsFolder\{id}"));
            }
            Command::OpenSettingsPage(address) => cx.open_url(address),
            Command::Work(work) => self.work(work, window, cx),
            Command::Organise(what) => tools::organise(what, self.run.clone(), window, cx),
            Command::ShowInExplorer(place) => self.show_in_explorer(place, window, cx),
            Command::OpenAndDownload(files) => self.open_now(files, window, cx),
            Command::KeepAndDownload(paths) => self.keep_now(paths, Keep::OnThisPc, window, cx),
            Command::ShareFolder(folder) => {
                let opened = Backend::engine(cx).network.share(folder);
                self.tell_failures(opened, |_| "window.share_failed", window, cx);
            }
            Command::Mount(image) => self.mount(image, window, cx),
            Command::UnlockDrive(root) => self.unlock_drive(root, window, cx),
            Command::LockDrive(root) => self.lock_drive(root, window, cx),
            Command::DriveTool(root, tool) => self.open_drive_tool(root, tool, window, cx),
            Command::Disconnect { root, force } => self.disconnect(root, force, window, cx),
            Command::MapDrive(folder) => self.map_drive(folder, window, cx),
            Command::Eject(root) => self.eject(root, window, cx),
            Command::RunOwn(command) => self.run_own(command, window, cx),
            Command::OpenWorkspace(name) => self.open_workspace(name, window, cx),
            Command::Pin(item) => self.pin(&item, window, cx),
            Command::Unpin(item) => self.unpin(&item, window, cx),
            Command::ShowColumn(id, is_visible) => {
                if let Some(folder) = self.active_pane().and_then(Pane::shown_folder).cloned() {
                    folder.update(cx, |folder, cx| folder.show_column(&id, is_visible, cx));
                }
            }
            Command::ChooseColumns => {
                if let Some(folder) = self.active_pane().and_then(Pane::shown_folder).cloned() {
                    choose_columns(folder, window, cx);
                }
            }
            Command::ShowMenu(position) => self.show_menu(position, window, cx),
            Command::CloseCover => self.close_cover(window, cx),
            Command::EditSettingsFile => self.edit_settings(window, cx),
            Command::QuitFully => app::quit(window, cx),
            Command::Tell(key) => self.tell(key, window, cx),
        }
    }

    /// Runs an action when it is allowed now. Otherwise it says why not, unless that is plain to see.
    pub fn run_action(&mut self, id: ActionId, window: &mut Window, cx: &mut Context<Self>) {
        let action = id.action();
        let ask_clipboard = action.needs.iter().any(|need| matches!(need, Needs::Clipboard | Needs::Content));
        if let Some(needs) = action.blocked_by(&self.situation(ask_clipboard, cx)) {
            use Needs::{Back, Forward, Selection, Up};
            if !matches!(needs, Selection | Back | Forward | Up) {
                self.tell(blocked(needs), window, cx);
            }
            return;
        }
        let job = Job::start(events::ACTION_RUN);
        if self.window_action(id, window, cx) || self.workspace_action(id, window, cx) {
            return job.done(None);
        }
        // The files lie under the page, so nothing may happen to them unseen.
        if self.cover().is_some() {
            self.tell("tools.busy", window, cx);
            return job.failed("tool_open");
        }
        if self.file_action(id, window, cx)
            || self.many_action(id, window, cx)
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
            NewPrivateWindow => open_private(cx),
            NewTab => {
                let same = Backend::engine(cx).settings.read(|settings| settings.new_tab) == NewTabShows::SameFolder;
                let here = self
                    .current()
                    .map(|(_, place)| place)
                    .filter(|place| same && !matches!(place, Place::Settings | Place::Tool(_)));
                self.open_tab(here.unwrap_or_else(|| opening::home(cx)), window, cx);
            }
            ReopenTab => self.reopen_tab(window, cx),
            // Later, because it may add to this window too.
            BringBackSession => cx.defer(session::bring_back_last),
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
            ShowTerminal => self.toggle_terminal(window, cx),
            SplitPanes => self.toggle_split(window, cx),
            SplitDown => self.toggle_split_down(window, cx),
            SwitchPane => self.switch_side(window, cx),
            SwapPanes => self.swap_sides(window, cx),
            GoBack => self.go_to(Step::Back, window, cx),
            GoForward => self.go_to(Step::Forward, window, cx),
            GoUp => self.go_to(Step::Up, window, cx),
            GoHome => self.go_to(Step::To(opening::home(cx)), window, cx),
            OpenStack => self.toggle_fan(window, cx),
            OpenRecycleBin => self.go_to(Step::To(Place::RecycleBin), window, cx),
            OpenPhotos => self.go_to(Step::To(Place::Photos), window, cx),
            ImportPhotos => self.go_to(Step::To(Place::Tool(Tool::Import)), window, cx),
            ShowThisPc => self.go_to(Step::To(Place::Tool(Tool::ThisPc)), window, cx),
            ShowNetwork => self.go_to(Step::To(Place::Tool(Tool::Network)), window, cx),
            MapDrive => self.map_drive(None, window, cx),
            ShowLibraries => self.go_to(Step::To(Place::Tool(Tool::Libraries)), window, cx),
            ShowControlPanel => self.go_to(Step::To(Place::Tool(Tool::ControlPanel)), window, cx),
            ShowChanges => self.go_to(Step::To(Place::Tool(Tool::Changes)), window, cx),
            ShowSpace => self.go_to(Step::To(Place::Tool(Tool::Space(None))), window, cx),
            EditAddress => self.edit_address(window, cx),
            Compare => self.compare(window, cx),
            SyncFolders => self.sync_folders(window, cx),
            FindDuplicates => {
                if let Some((_, Place::Folder(folder))) = self.current() {
                    self.go_to(Step::To(Place::Tool(Tool::Duplicates(folder))), window, cx);
                }
            }
            FindVisited => self.find_visited(window, cx),
            OpenPin1 | OpenPin2 | OpenPin3 | OpenPin4 | OpenPin5 | OpenPin6 | OpenPin7 | OpenPin8 | OpenPin9 => {
                let at = OPEN_PIN.iter().position(|open| *open == id);
                self.open_pin(at.unwrap_or_default(), window, cx);
            }
            ConnectToServer => self.run(Command::EditServer(None), window, cx),
            ShowUndoHistory => self.transfers.update(cx, |transfers, cx| transfers.show_history(window, cx)),
            ShowShelf => self.toggle_shelf(window, cx),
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
            (Open | OpenInNewTab, _) if let Some(folder) = self.far_folder(cx) => {
                let is_here = id == Open;
                self.run(if is_here { Command::Go(folder) } else { Command::GoInNewTab(folder) }, window, cx);
            }
            (KeepOnThisPc, _) => self.keep_selected(Keep::OnThisPc, window, cx),
            (FreeUpSpace, _) => self.keep_selected(Keep::Online, window, cx),
            (Open, _) => self.open_items(items(self, cx), false, window, cx),
            (OpenInNewTab, _) => self.open_items(items(self, cx), true, window, cx),
            (OpenWith, _) => {
                if let Some(item) = items(self, cx).into_iter().next() {
                    self.choose_app(item, window, cx);
                }
            }
            (OpenInEditor, Some(folder)) => {
                let selected = items(self, cx);
                self.open_in_editor(if selected.is_empty() { vec![folder] } else { selected }, window, cx);
            }
            (OpenTerminal | OpenTerminalAsAdmin, Some(folder)) => {
                self.open_terminal(folder, id == OpenTerminalAsAdmin, window, cx);
            }
            (ShowInExplorer, folder) => {
                if let Some(place) = items(self, cx).into_iter().next().or(folder) {
                    self.show_in_explorer(place, window, cx);
                }
            }
            (Share, _) => {
                // What is in the Recycle Bin has another name there, and what is on a server is not on this PC.
                let is_elsewhere = |place: &Place| match place {
                    Place::Folder(folder) => is_remote(folder),
                    other => *other == Place::RecycleBin,
                };
                let is_elsewhere = self.current().is_some_and(|(_, place)| is_elsewhere(&place));
                let items = if is_elsewhere { Vec::new() } else { items(self, cx) };
                sharing::share(items, window, cx);
            }
            (Preview, _) => self.toggle_preview(window, cx),
            (Pin, _) => {
                for item in items(self, cx) {
                    self.pin(&item, window, cx);
                }
            }
            (Cut | Copy, _) => self.put_on_clipboard(id == Cut, window, cx),
            (GoToTarget, _) => self.go_to_target(window, cx),
            (CopyPath, _) => menus::copy_paths(&items(self, cx), cx),
            (CopyName | CopyPathQuoted | CopyPathRelative | CopyPathNetwork | CopyPathLinux | CopyPathWeb, _) => {
                if let Some(style) = menus::path_style(id) {
                    self.copy_paths_as(items(self, cx), style, window, cx);
                }
            }
            (ShowProperties, folder) => {
                let chosen = chosen_or(items(self, cx), folder);
                if !chosen.is_empty() {
                    self.show_properties(chosen, window, cx);
                }
            }
            (CheckForViruses, folder) => {
                let chosen = chosen_or(items(self, cx), folder);
                if !chosen.is_empty() {
                    scan::show(chosen, self.run.clone(), window, cx);
                }
            }
            (OlderVersions, folder) => {
                if let Some(item) = chosen_or(items(self, cx), folder).into_iter().next() {
                    versions::show(item, self.run.clone(), window, cx);
                }
            }
            (Paste, Some(to)) => self.paste(to, window, cx),
            (PasteSpecial, Some(to)) => self.paste_special(to, window, cx),
            (MakeLink, Some(to)) => self.choose_link(items(self, cx), to, window, cx),
            (FolderFromSelection, _) => self.work(FileWork::Gather(items(self, cx)), window, cx),
            (Delete | DeleteForever, _) => {
                let work = FileWork::Delete { items: items(self, cx), forever: id == DeleteForever };
                self.work(work, window, cx);
            }
            (NewFolder, Some(inside)) => self.work(FileWork::NewFolder { inside }, window, cx),
            (NewFile, Some(inside)) => self.work(FileWork::NewFile { inside }, window, cx),
            (RestoreFromBin, _) => self.work(FileWork::Restore(items(self, cx)), window, cx),
            (EmptyRecycleBin, _) => self.work(FileWork::EmptyRecycleBin(None), window, cx),
            (Undo, _) => self.work(FileWork::Undo, window, cx),
            (Redo, _) => self.work(FileWork::Redo, window, cx),
            (Rename, _) if self.situation(false, cx).selected > 1 => self.show_batch_rename(window, cx),
            (Checksums, _) => {
                let (items, run) = (items(self, cx), self.run.clone());
                let page = cx.new(|cx| tools::Checksums::new(items, run, window, cx));
                self.show_cover(CoverPage::Checksums(page), window, cx);
            }
            (PutOnShelf, _) => self.put_on_shelf(items(self, cx), window, cx),
            (CopyToOtherPane | MoveToOtherPane, _) => self.send_across(id == MoveToOtherPane, window, cx),
            (CopyTo | MoveTo, _) => {
                let items = items(self, cx);
                self.transfers.update(cx, |transfers, cx| transfers.pick(items, id == MoveTo, window, cx));
            }
            (id, Some(folder)) => return self.archive_action(id, folder, window, cx),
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
            None => match self.both_folders(cx) {
                Ok([left, right]) => Tool::Compare(left, right),
                Err(needs) => return self.tell(blocked(needs), window, cx),
            },
        };
        self.go_to(Step::To(Place::Tool(tool)), window, cx);
    }

    fn sync_folders(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self.active_pane().and_then(Pane::shown_folder).and_then(|view| view.read(cx).two_selected());
        let folders = match selected {
            Some([(left, ItemKind::Folder), (right, ItemKind::Folder)]) => Ok([left, right]),
            Some(_) => return self.tell("window.not_folders", window, cx),
            None => self.both_folders(cx),
        };
        match folders {
            Ok([left, right]) => self.go_to(Step::To(Place::Tool(Tool::Sync(left, right))), window, cx),
            Err(needs) => self.tell(blocked(needs), window, cx),
        }
    }

    /// The folders of both sides, the left one first. The action itself only asks about the active side.
    fn both_folders(&self, cx: &Context<Self>) -> Result<[ItemPath; 2], Needs> {
        let (id, _) = self.active_key().ok_or(Needs::Two)?;
        let folder = |side| {
            let shown = self.active_panes().and_then(|panes| panes.side(side)).ok_or(Needs::Two)?;
            let Place::Folder(folder) = &shown.current().place else { return Err(Needs::Two) };
            let view = self.panes.get(&(id, side)).and_then(Pane::shown_folder);
            match view.is_some_and(|view| view.read(cx).archive().is_some()) {
                true => Err(Needs::OnDisk),
                false if is_remote(folder) => Err(Needs::OnThisPc),
                false => Ok(folder.clone()),
            }
        };
        Ok([folder(Side::Left)?, folder(Side::Right)?])
    }

    fn show_properties(&mut self, items: Vec<ItemPath>, window: &mut Window, cx: &mut Context<Self>) {
        properties::show(items, self.run.clone(), window, cx);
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

    /// With two panes, a relative path starts in the other one.
    fn copy_paths_as(&self, items: Vec<ItemPath>, style: PathStyle, window: &mut Window, cx: &mut Context<Self>) {
        let from = self.active_panes().and_then(|panes| panes.copy_target().ok()).cloned();
        menus::copy_paths_as(items, style, from, self.run.clone(), window, cx);
    }

    pub(super) fn work(&mut self, work: FileWork, window: &mut Window, cx: &mut Context<Self>) {
        self.remember_paste(&work, cx);
        let id = self.transfers.update(cx, |transfers, cx| transfers.start(work, window, cx));
        self.remember_work(id, cx);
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
            // Nothing looks through all folders of a server.
            Some(Place::Folder(folder)) if !is_remote(folder) => Some(folder.clone()),
            _ => None,
        };
        let now = self.situation(true, cx);
        self.palette.update(cx, |palette, cx| palette.show(folder, now, window, cx));
    }

    fn show_menu(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(place) = self.active_panes().map(|panes| panes.active().current().place.clone()) else { return };
        let (items, now) = (self.selected(cx), self.situation(true, cx));
        let (shown, run) = (self.shown(cx), self.run.clone());
        let one = self.active_pane().and_then(|pane| pane.shown_folder()?.read(cx).only_selected());
        let is_folder = one.is_some_and(|(_, item)| item.kind == ItemKind::Folder);
        menus::show(menus::Request { items: items.into(), is_folder, place, now, shown, position, run }, window, cx);
    }

    /// How the active folder is shown, for the check marks of the menus.
    pub(super) fn shown(&self, cx: &Context<Self>) -> menus::Shown {
        let view = self.active_pane().and_then(|pane| pane.shown_folder()).map(|folder| folder.read(cx).view(cx));
        let (hidden, details) =
            Backend::engine(cx).settings.read(|settings| (settings.show_hidden, settings.show_details));
        let bin_drives = self.active_pane().and_then(|pane| pane.shown_folder()).map(|bin| bin.read(cx).bin_drives());
        let named = |root: ItemPath| (words::folder_name(&root, &self.sidebar.drives).into(), root);
        let bin_drives = bin_drives.unwrap_or_default().into_iter().map(named).collect();
        view.map_or_else(Default::default, |view| menus::Shown {
            bin_drives,
            view_as: view.view_as,
            is_flat: view.is_flat,
            order: view.order,
            group: view.group,
            source: view.source,
            content: view.content,
            hidden,
            columns: view.columns,
            details,
            in_photos: self.active_panes().is_some_and(|panes| panes.active().current().place == Place::Photos),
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
        let can_paste = ask_clipboard && Backend::engine(cx).shell.can_paste();
        let (can_reopen, can_bring_back) = session::can_bring_back(cx);
        let archive = self.open_archive(cx);
        let facts = pane.facts(cx);
        Situation {
            selected: facts.selected,
            in_cloud: facts.is_in_cloud,
            in_folder: matches!(place, Place::Folder(_)),
            in_list: matches!(place, Place::Photos | Place::List(_)),
            on_server: matches!(place, Place::Folder(folder) if is_remote(folder)),
            in_recycle_bin: *place == Place::RecycleBin,
            can_paste,
            can_paste_special: can_paste || ask_clipboard && Backend::engine(cx).shell.has_content(),
            can_go_back: history.can_go_back(),
            can_go_forward: history.can_go_forward(),
            can_go_up: history.can_go_up()
                && (history.above() != Some(Place::Home) || opening::home(cx) == Place::Home),
            is_split: panes.is_split(),
            other_in_folder: panes.copy_target().is_ok(),
            can_undo: transfers.can_undo(),
            can_redo: transfers.can_redo(),
            can_reopen,
            can_bring_back,
            pins: self.sidebar.pins.len(),
            in_workspace: self.workspace.is_some(),
            is_read_only: archive.as_ref().is_some_and(|archive| !archive.can_change),
            in_archive: archive.is_some(),
            only_archives: facts.only_archives,
            two_folders: facts.two_folders,
            is_private: Backend::engine(cx).is_private,
        }
    }

    /// What has the keyboard now.
    pub(super) fn focus_now(&self, window: &mut Window, cx: &mut Context<Self>) -> Focus {
        if window.has_focused_input(cx) || self.is_in_terminal(window, cx) {
            return Focus::TextBox;
        }
        let in_files = self
            .active_pane()
            .is_some_and(|pane| pane.shown_folder().is_some() && pane.focus.contains_focused(window, cx));
        if in_files { Focus::Files } else { Focus::Other }
    }

    /// Shows `text` at the bottom, in place of the last one with the same `key`.
    pub(super) fn say(
        &mut self,
        key: &'static str,
        text: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let message = Notification::new().id1::<Message>(key).message(text).placement(Anchor::BottomCenter);
        window.push_notification(message, cx);
    }

    /// A short message at the bottom. `key` is from `assets/languages`.
    pub(super) fn tell(&mut self, key: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.say(key, t(key), window, cx);
    }
}

/// What is selected, or else the open folder.
fn chosen_or(mut chosen: Vec<ItemPath>, folder: Option<ItemPath>) -> Vec<ItemPath> {
    if chosen.is_empty() {
        chosen.extend(folder);
    }
    chosen
}

/// A private window belongs to a copy of the app of its own.
fn open_private(cx: &mut gpui::App) {
    let started = Backend::engine(cx).open_private();
    cx.spawn(async move |cx| {
        let is_open = match started {
            Ok(started) => started.next().await == Some(true),
            Err(_) => false,
        };
        if !is_open {
            cx.update(|cx| super::tell("window.private_failed", cx));
        }
    })
    .detach();
}
