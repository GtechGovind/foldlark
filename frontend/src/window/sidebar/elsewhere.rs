//! The rows for places that are not simply on a drive: network drives, servers, Linux systems and cloud folders.

use backend_core::{
    actions::ActionId,
    navigation::{Place, is_remote, split_remote},
};
use backend_engine::{
    drives::{DriveKind, linux_path, linux_root},
    places::CloudRoot,
    remote::Server,
};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, StatefulInteractiveElement,
    prelude::FluentBuilder,
};

use super::rows::{note, opens, right_click, row_name, sign};
use crate::{
    app::{Arrive, Backend, Command},
    menus::{self, Leaves, Tools},
    ui::text::t,
    window::MainWindow,
};

impl MainWindow {
    /// The drives of this PC itself.
    pub(super) fn drive_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let own = self.sidebar.drives.iter().filter(|drive| drive.kind != DriveKind::Network);
        own.map(|drive| self.drive_row(drive, cx)).collect()
    }

    pub(super) fn elsewhere_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let drives = self.sidebar.drives.iter().filter(|drive| drive.kind == DriveKind::Network);
        let mut rows: Vec<_> = drives.map(|drive| self.drive_row(drive, cx)).collect();
        for server in Backend::engine(cx).remote.servers() {
            rows.push(self.server_row(server, cx));
        }
        rows.extend(self.sidebar.linux.iter().map(|system| self.linux_row(system, cx)));
        rows.extend(self.cloud_folders().map(|root| self.cloud_row(root, cx)));
        let add = t("servers.connect_to");
        rows.push(
            self.row("connect", add.into(), add.into(), false, cx)
                .debug_selector(|| "connect-to-server".into())
                .child(sign("plus", false, cx))
                .child(row_name(add.into()))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.sidebar.popup = None;
                    this.run_action(ActionId::ConnectToServer, window, cx);
                }))
                .into_any_element(),
        );
        rows
    }

    /// Some services make a drive of their own, which has a row already.
    fn cloud_folders(&self) -> impl Iterator<Item = &CloudRoot> {
        let has_drive = |root: &&CloudRoot| self.sidebar.drives.iter().any(|drive| drive.root == root.folder);
        self.sidebar.cloud.iter().filter(move |root| !has_drive(root))
    }

    /// Whether the active pane shows a place that belongs into this section.
    pub(super) fn is_elsewhere(&self, folder: &std::path::Path) -> bool {
        let mut network = self.sidebar.drives.iter().filter(|drive| drive.kind == DriveKind::Network);
        is_remote(folder)
            || linux_path(folder).is_some()
            || network.any(|drive| folder.starts_with(&drive.root))
            || self.cloud_folders().any(|root| folder.starts_with(&root.folder))
    }

    fn server_row(&self, server: Server, cx: &mut Context<Self>) -> AnyElement {
        let place = self.active_panes().map(|panes| &panes.active().current().place);
        let here = match place {
            Some(Place::Folder(folder)) => split_remote(folder).is_some_and(|(name, _)| name == server.name),
            _ => false,
        };
        let problem = (!server.is_private()).then(|| t("servers.not_private"));
        let name = server.name.clone();
        let label = problem.map_or_else(|| name.clone(), |problem| format!("{name}, {problem}"));
        let tooltip = problem.map_or(server.host, |problem| format!("{problem}. {}", t("servers.not_private.why")));
        let (opened, menu, keys, selector) = (name.clone(), name.clone(), name.clone(), format!("server-{name}"));
        let row = self
            .row(gpui::SharedString::from(selector.clone()), label.into(), tooltip.into(), here, cx)
            .debug_selector(move || selector)
            .child(sign("network", here, cx))
            .child(row_name(name.into()))
            .children(problem.map(|problem| note(problem.into(), cx)))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.sidebar.popup = None;
                this.run(Command::OpenServer { name: opened.clone(), then: Arrive::Here }, window, cx);
            }))
            // What the right mouse button offers, for the keyboard.
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let command = match event.keystroke.key.as_str() {
                    "f2" => Command::EditServer(Some(keys.clone())),
                    "delete" => Command::RemoveServer(keys.clone()),
                    _ => return,
                };
                cx.stop_propagation();
                this.sidebar.popup = None;
                this.run(command, window, cx);
            }));
        right_click(row, cx, move |_, _| menus::server_menu(&menu)).into_any_element()
    }

    fn linux_row(&self, system: &str, cx: &mut Context<Self>) -> AnyElement {
        let root = linux_root(system);
        let place = Place::Folder(root.clone());
        let is_here = self.is_here(&place);
        let label = format!("{system}, {}", t("window.drive.linux"));
        self.row(
            gpui::SharedString::from(format!("linux-{system}")),
            label.into(),
            t("window.drive.linux").into(),
            is_here,
            cx,
        )
        .child(sign("terminal", is_here, cx))
        .child(row_name(system.to_owned().into()))
        .map(|row| opens(row, place, cx))
        .map(|row| right_click(row, cx, move |_, _| menus::drive_menu(&root, Leaves::Never, Tools::None)))
        .into_any_element()
    }
}
