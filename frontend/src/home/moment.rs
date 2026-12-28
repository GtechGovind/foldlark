//! The parts of Home that change with the moment: what to open together again, and the drives that were plugged in.

use std::{rc::Rc, time::SystemTime};

use backend_core::items::{ItemKind, ItemPath};
use backend_engine::home::{Drive, DriveKind, DriveState, SuggestedGroup};
use gpui::{Context, FontWeight, IntoElement, SharedString, Styled, Task, Window, div, prelude::*, px};

use super::{
    HomeView, Item, Parts,
    draw::{line_of, titled},
    menu::Target,
    parts::{draw_row, press},
    words,
};
use crate::{
    app::{Backend, Command},
    files::file_icon,
    ui::{
        controls::quiet,
        icons::{self, icon},
        text::{t, t_with},
        theme::{colors, sizes},
    },
};

const GROUPS: usize = 2;
/// Narrower ones go on to the next line.
const GROUP: f32 = 260.;

/// Files and apps that one click opens again.
pub(super) struct Group {
    pub name: SharedString,
    /// The names of all that is opened.
    pub about: SharedString,
    pub when: SharedString,
    pub project: Option<ItemPath>,
    pub files: Vec<ItemPath>,
    pub apps: Vec<String>,
}

/// A connected drive with its newest files.
pub(super) struct Device {
    root: ItemPath,
    name: SharedString,
    pub files: Vec<Rc<Item>>,
    /// Dropping it stops the look.
    _look: Task<()>,
}

impl Group {
    pub fn new(group: SuggestedGroup, now: SystemTime, offset: i64) -> Self {
        let files = group.files.iter().map(|file| words::name(file).to_string());
        let names: Vec<String> = files.chain(group.apps.iter().map(|(_, name)| name.clone())).collect();
        Self {
            name: group.project.as_deref().map_or_else(|| t("home.together.last").into(), words::name),
            about: names.join(", ").into(),
            when: words::when(Some(group.used), now, offset),
            project: group.project,
            files: group.files,
            apps: group.apps.into_iter().map(|(id, _)| id).collect(),
        }
    }
}

impl HomeView {
    /// All drives, whenever one comes or goes. Those that can be unplugged show their newest files.
    pub fn drives_changed(&mut self, drives: &[Drive], cx: &mut Context<Self>) {
        let is_there =
            |drive: &&Drive| drive.kind == DriveKind::Removable && matches!(drive.state, DriveState::Ready(_));
        let connected: Vec<&Drive> = drives.iter().filter(is_there).collect();
        let before = self.devices.len();
        self.devices.retain(|device| connected.iter().any(|drive| drive.root == device.root));
        let mut is_new = self.devices.len() != before;
        for drive in connected {
            if !self.devices.iter().any(|device| device.root == drive.root) {
                is_new = true;
                let look = self.look_at(drive.root.clone(), cx);
                let name = words::drive(drive).0;
                self.devices.push(Device { root: drive.root.clone(), name, files: Vec::new(), _look: look });
            }
        }
        if is_new {
            self.engine.plugged_in(self.devices.iter().map(|device| device.root.clone()).collect());
            // The order looks at what is connected.
            self.load_page(cx);
            cx.notify();
        }
    }

    /// Photos may have come onto a drive since it was looked at.
    pub(super) fn look_at_devices(&mut self, cx: &mut Context<Self>) {
        for at in 0..self.devices.len() {
            self.devices[at]._look = self.look_at(self.devices[at].root.clone(), cx);
        }
    }

    fn look_at(&self, root: ItemPath, cx: &mut Context<Self>) -> Task<()> {
        if !Parts::wanted(cx).devices {
            return Task::ready(());
        }
        // Without a thread the drive shows no files here. It is in the sidebar all the same.
        let Ok(look) = self.engine.newest_on(root.clone()) else { return Task::ready(()) };
        cx.spawn(async move |this, cx| {
            let Some(files) = look.next().await else { return };
            // The window may be closed by now.
            let _ = this.update(cx, |this, cx| {
                let (now, offset) = (SystemTime::now(), Backend::engine(cx).files.clock_offset());
                if let Some(device) = this.devices.iter_mut().find(|device| device.root == root) {
                    // The title says already on which drive it is.
                    let item = |file| {
                        let item = Item::new(file, ItemKind::File, now, offset);
                        let about = item.path.parent().map(words::name).unwrap_or_default();
                        Rc::new(Item { about, ..item })
                    };
                    device.files = files.into_iter().map(item).collect();
                    cx.notify();
                }
            });
        })
    }

    pub(super) fn has_devices(&self) -> bool {
        self.devices.iter().any(|device| !device.files.is_empty())
    }

    pub(super) fn draw_devices(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let mut place = 0;
        let mut parts = Vec::new();
        for device in self.devices.iter().filter(|device| !device.files.is_empty()) {
            let title = t_with("home.device", &device.name);
            let rows: Vec<_> = device
                .files
                .iter()
                .map(|file| {
                    place += 1;
                    draw_row("home-device", file, place - 1, cx).into_any_element()
                })
                .collect();
            parts.push(titled(title, cx).children(rows));
        }
        div().flex().flex_col().gap(px(30.)).children(parts)
    }

    pub(super) fn draw_groups(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let groups = self.groups.iter().enumerate().map(|(place, group)| draw_group(group, place, cx));
        titled(t("home.together"), cx).child(line_of(16., groups, GROUPS, GROUP).pt(px(10.)))
    }

    pub(super) fn open_group(&self, group: &Group, window: &mut Window, cx: &mut Context<Self>) {
        if !group.files.is_empty() {
            self.send(Command::Open(group.files.clone()), window, cx);
        }
        for app in &group.apps {
            self.send(Command::StartApp(app.clone()), window, cx);
        }
    }
}

fn draw_group(group: &Rc<Group>, place: usize, cx: &Context<HomeView>) -> impl IntoElement + use<> {
    let colors = colors(cx);
    let sign = match group.files.first() {
        Some(file) if group.project.is_none() => file_icon(file, 30., cx),
        _ => icons::folder(px(30.), cx).into_any_element(),
    };
    let label = format!("{}, {}, {}, {}", t("home.together.open"), group.name, group.about, group.when);
    let opened = group.clone();
    press(("home-group", place), label, Target::Group(group.clone()), cx, |line| {
        line.w_full()
            .gap(px(14.))
            .p(px(16.))
            .rounded(px(14.))
            .bg(quiet(cx))
            .child(sign)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().font_weight(FontWeight(620.)).child(group.name.clone()))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(sizes(cx).text - 1.))
                            .text_color(colors.muted)
                            .child(group.about.clone()),
                    ),
            )
            .child(div().flex_none().text_color(colors.muted).child(group.when.clone()))
            .child(icon("window", px(18.)).flex_none().text_color(colors.muted))
            .on_click(cx.listener(move |view, _, window, cx| view.open_group(&opened, window, cx)))
    })
}
