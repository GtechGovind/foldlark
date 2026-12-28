//! This PC: the folders of the user and all drives, with their space, type and state.

use backend_core::{
    items::ItemPath,
    navigation::{Place, Tool},
};
use backend_engine::{
    drives::{Drive, DriveKind, DriveState, Volume},
    eject::Care,
};
use gpui::{
    AnyElement, ClickEvent, Context, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    ParentElement, Pixels, Point, Render, Role, SharedString, StatefulInteractiveElement, Styled, Task, Window, div,
    prelude::FluentBuilder, px, relative,
};
use gpui_component::scroll::ScrollableElement;

use super::page::{INSIDE, arrows, note, page, waiting};
use crate::{
    app::{Backend, Command, Run},
    home::{opens_menu, words::health_hint},
    menus::{self, Leaves, Tools},
    ui::{
        controls::{icon_button, pressable, quiet},
        icons::{self, icon},
        text::{size, t, t_with},
        theme::{colors, sizes},
        touch,
    },
    window::words::{drive_name, folder_name, leaves, tools},
};

pub struct DrivesView {
    run: Run,
    /// Without a split view. The pane says it when it draws the page.
    pub(super) is_alone: bool,
    folders: Vec<ItemPath>,
    /// `None` until Windows has named them.
    drives: Option<Vec<Drive>>,
    /// Those that open as a folder on another drive. They have no letter, or one more way in.
    mounted: Vec<Drive>,
    care: Vec<Care>,
    _drives: Task<()>,
    _mounted: Task<()>,
    /// Dropping it ends the work.
    asking: Task<()>,
}

impl DrivesView {
    pub fn new(run: Run, cx: &mut Context<Self>) -> Self {
        let engine = Backend::engine(cx);
        let drives = match engine.drives.watch() {
            Ok(drives) => cx.spawn(async move |view, cx| {
                while let Some(drives) = drives.next().await {
                    if view.update(cx, |view, cx| view.show(drives, cx)).is_err() {
                        return;
                    }
                }
            }),
            // The engine logs it, and the page says that there are none.
            Err(_) => Task::ready(()),
        };
        let mounted = match engine.drives.in_folders() {
            Ok(mounted) => cx.spawn(async move |view, cx| {
                while let Some(mounted) = mounted.next().await {
                    let shown = view.update(cx, |view, cx| {
                        view.mounted = mounted;
                        cx.notify();
                    });
                    if shown.is_err() {
                        return;
                    }
                }
            }),
            // The engine logs it. The folders are still there, only not in this list.
            Err(_) => Task::ready(()),
        };
        Self {
            run,
            is_alone: true,
            folders: engine.places.my_folders(),
            drives: None,
            mounted: Vec::new(),
            care: Vec::new(),
            _drives: drives,
            _mounted: mounted,
            asking: Task::ready(()),
        }
    }

    /// F5. The old drives stay in sight until the new ones come.
    pub(super) fn look(&mut self, cx: &mut Context<Self>) {
        let mut new = Self::new(self.run.clone(), cx);
        (new.is_alone, new.drives) = (self.is_alone, self.drives.take());
        *self = new;
        cx.notify();
    }

    fn all(&self) -> impl Iterator<Item = &Drive> {
        self.drives.iter().flatten().chain(&self.mounted)
    }

    fn show(&mut self, drives: Vec<Drive>, cx: &mut Context<Self>) {
        let own = drives.iter().filter(|drive| drive.kind != DriveKind::Network);
        let roots: Vec<_> =
            own.filter(|drive| matches!(drive.state, DriveState::Ready(_))).map(|drive| drive.root.clone()).collect();
        self.drives = Some(drives);
        if !roots.iter().eq(self.care.iter().map(|care| &care.root)) {
            self.ask_care(roots, cx);
        }
        cx.notify();
    }

    fn ask_care(&mut self, roots: Vec<ItemPath>, cx: &mut Context<Self>) {
        // Without a thread there is no hint and no Eject here. The menu still has it.
        let Ok(running) = Backend::engine(cx).drives.care(roots) else { return };
        self.asking = cx.spawn(async move |view, cx| {
            while let Some(care) = running.next().await {
                let shown = view.update(cx, |view, cx| {
                    view.care = care;
                    cx.notify();
                });
                if shown.is_err() {
                    return;
                }
            }
        });
    }

    fn send(&self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        let run = self.run.clone();
        // The window reads this page while it runs a command, so it must not be busy with this click.
        window.defer(cx, move |window, cx| run(command, window, cx));
    }

    fn go(&self, folder: &ItemPath, event: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let place = Place::Folder(folder.clone());
        let in_new_tab = event.modifiers().secondary(cx);
        self.send(if in_new_tab { Command::GoInNewTab(place) } else { Command::Go(place) }, window, cx);
    }

    fn folder(&self, at: usize, folder: &ItemPath, cx: &mut Context<Self>) -> AnyElement {
        let (name, opened, colors) = (folder_name(folder, &[]), folder.clone(), colors(cx));
        pressable(("my-folder", at), name.clone(), cx)
            .debug_selector(|| format!("my-folder-{at}"))
            .h(px(touch::target(44.)))
            .px(px(INSIDE - 1.))
            .gap(px(10.))
            .rounded(px(10.))
            .cursor_pointer()
            .hover(move |row| row.bg(colors.raised))
            .child(icons::folder(px(26.), cx))
            .child(name)
            .on_click(cx.listener(move |view, event, window, cx| view.go(&opened, event, window, cx)))
            .into_any_element()
    }

    fn open_menu(&self, root: &ItemPath, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let drive = self.all().find(|drive| drive.root == *root);
        let care = self.care.iter().find(|care| care.root == *root);
        let can_eject = care.is_some_and(|care| care.can_eject);
        let tools = drive.map_or(Tools::None, |drive| tools(drive, care.and_then(|care| care.protection)));
        let leaves = drive.map_or(Leaves::Never, |drive| leaves(drive.kind, can_eject));
        menus::open(menus::drive_menu(root, leaves, tools), at, self.run.clone(), window, cx);
    }

    fn drive(&self, at: usize, drive: &Drive, cx: &mut Context<Self>) -> AnyElement {
        let colors = colors(cx);
        let care = self.care.iter().find(|care| care.root == drive.root);
        let hint = care.and_then(|care| health_hint(care.health?)).map(t);
        let (name, facts, used) = (drive_name(drive), facts(drive), used(drive));
        let label = [Some(name.as_str()), Some(&facts), hint].into_iter().flatten().collect::<Vec<_>>().join(", ");
        let sign = match drive.kind {
            DriveKind::Network => "network",
            DriveKind::Removable => "usb",
            _ => "drive",
        };
        let (opened, of_mouse, of_key) = (drive.root.clone(), drive.root.clone(), drive.root.clone());
        let small = sizes(cx).text - 1.;
        let row =
            pressable(("pc-drive", at), label, cx)
                .debug_selector(|| format!("pc-drive-{at}"))
                .flex_1()
                .min_w_0()
                .py(px(10.))
                .px(px(INSIDE - 1.))
                .gap(px(16.))
                .rounded(px(12.))
                .cursor_pointer()
                .hover(move |row| row.bg(colors.raised))
                .child(icon(sign, px(26.)).text_color(colors.text))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().font_weight(FontWeight(600.)).child(name.clone()))
                        .child(div().text_size(px(small)).text_color(colors.muted).child(facts))
                        .children(hint.map(|hint| div().text_size(px(small)).text_color(colors.danger).child(hint)))
                        // The empty bar keeps its place, so the page does not move when the drive answers.
                        .child(div().mt(px(8.)).h(px(5.)).rounded(px(3.)).bg(quiet(cx)).overflow_hidden().children(
                            used.map(|used| div().h_full().w(relative(used)).rounded(px(3.)).bg(colors.accent)),
                        )),
                )
                .on_click(cx.listener(move |view, event, window, cx| view.go(&opened, event, window, cx)))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |view, event: &gpui::MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        view.open_menu(&of_mouse, event.position, window, cx);
                    }),
                )
                .on_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
                    if opens_menu(event) {
                        cx.stop_propagation();
                        let middle = window.viewport_size();
                        view.open_menu(&of_key, gpui::point(middle.width / 2., middle.height / 3.), window, cx);
                    }
                }));
        let root = drive.root.clone();
        let eject = care.is_some_and(|care| care.can_eject).then(|| {
            icon_button(("pc-eject", at), "eject", t_with("home.drive.eject", &name))
                .on_click(cx.listener(move |view, _, window, cx| view.send(Command::Eject(root.clone()), window, cx)))
        });
        let root = drive.root.clone();
        let more =
            icon_button(("pc-more", at), "more", t_with("tools.drives.more", &name)).on_click(cx.listener(
                move |view, event: &ClickEvent, window, cx| view.open_menu(&root, event.position(), window, cx),
            ));
        div().flex().items_center().gap(px(8.)).child(row).children(eject).child(more).into_any_element()
    }
}

/// Such as "USB drive, exFAT, 12 GB free of 64 GB", or why nothing is known.
fn facts(drive: &Drive) -> String {
    let kind = t(match drive.kind {
        DriveKind::Fixed => "window.drive.fixed",
        DriveKind::Removable => "window.drive.removable",
        DriveKind::Network => "window.drive.network",
        DriveKind::Disc => "window.drive.disc",
        DriveKind::Memory => "window.drive.memory",
        DriveKind::Unknown => "window.drive.unknown",
    });
    let state = match &drive.state {
        DriveState::Ready(Volume { file_system, space, .. }) => {
            let text = t("tools.drives.space").replacen("{free}", &size(space.free), 1);
            return [kind, file_system, &text.replacen("{total}", &size(space.total), 1)].join(", ");
        }
        DriveState::Waiting => "home.drive.waiting",
        DriveState::Unavailable(error) if error.code() == "drive_gone" => "home.drive.empty",
        DriveState::Unavailable(error) if error.code() == "locked" => "home.drive.locked",
        DriveState::Unavailable(_) => "home.drive.closed",
        DriveState::NotAnswering => "home.drive.silent",
    };
    format!("{kind}, {}", t(state))
}

/// From 0 to 1, when known.
fn used(drive: &Drive) -> Option<f32> {
    let DriveState::Ready(volume) = &drive.state else { return None };
    let total = volume.space.total;
    (total > 0).then(|| (1.0 - volume.space.free as f64 / total as f64).clamp(0.0, 1.0) as f32)
}

fn heading(key: &'static str, cx: &Context<DrivesView>) -> impl IntoElement + use<> {
    div()
        .id(key)
        .role(Role::Heading)
        .aria_label(t(key))
        .px(px(INSIDE))
        .pt(px(14.))
        .pb(px(6.))
        .text_size(px(sizes(cx).text + 2.))
        .font_weight(FontWeight(650.))
        .child(SharedString::from(t(key)))
}

impl Render for DrivesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let folders: Vec<_> = self.folders.iter().enumerate().map(|(at, path)| self.folder(at, path, cx)).collect();
        let is_empty = self.drives.as_ref().is_some_and(Vec::is_empty);
        let mut drives: Vec<_> = self.all().enumerate().map(|(at, drive)| self.drive(at, drive, cx)).collect();
        let mounted = drives.split_off(drives.len() - self.mounted.len());
        let list = div()
            .pb(px(20.))
            .child(heading("tools.drives.folders", cx))
            .child(div().flex().flex_wrap().gap(px(4.)).children(folders))
            .child(heading("tools.drives.drives", cx))
            .children(drives)
            .when(self.drives.is_none(), |list| list.child(waiting("tools.drives.looking", cx)))
            .when(!mounted.is_empty(), |list| list.child(heading("tools.drives.mounted", cx)).children(mounted))
            .when(is_empty, |list| list.child(note(t("tools.drives.none"), cx)));
        arrows(page(&Tool::ThisPc, self.is_alone, Vec::new(), cx))
            .child(div().flex_1().min_h_0().child(list).overflow_y_scrollbar())
    }
}

#[cfg(test)]
#[path = "../../tests/unit/tools/drives.rs"]
mod tests;
