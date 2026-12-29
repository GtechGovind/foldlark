//! The page "Network": devices that were remembered for sharing, and every connection the app and its plugins made.

use std::{io, time::SystemTime};

use backend_core::{
    logs::ledger::{Entry, Purpose},
    settings::{KnownDevice, Settings},
};
use gpui::{
    AnyElement, App, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    Stateful, StatefulInteractiveElement, Styled, Task, div, px,
};

use super::{
    SettingsView,
    controls::{button, switch},
    draw::row,
    options::{Control, Group, Page, Part, Setting},
};
use crate::{
    app::{Backend, change_settings, follow_changes},
    home::words::when,
    tools::message,
    ui::{
        controls::icon_button,
        text::{number, size, t, t_with},
        theme::{colors, letters},
    },
    window,
};

/// Nobody reads more lines than this.
const MOST: usize = 100;

pub const PAGE: Page = Page {
    title: "settings.network",
    icon: "network",
    columns: [
        &[
            Group {
                title: "settings.known_devices",
                rows: &[Setting { label: "settings.known_devices", control: Control::Part(Part::KnownDevices) }],
            },
            Group {
                title: "settings.connections",
                rows: &[Setting { label: "settings.connections", control: Control::Part(Part::Connections) }],
            },
        ],
        &[],
    ],
};

#[derive(Default)]
pub struct ConnectionList {
    /// `None` until the list was read the first time.
    read: Option<io::Result<Vec<Entry>>>,
    /// Reads or clears the list.
    work: Option<Task<()>>,
}

impl SettingsView {
    pub(super) fn read_connections(&mut self, cx: &mut Context<Self>) {
        let reading = match Backend::engine(cx).connections.read() {
            Ok(reading) => reading,
            Err(error) => {
                self.connections.read = Some(Err(error));
                return cx.notify();
            }
        };
        self.connections.work = Some(cx.spawn(async move |view, cx| {
            let read = reading.next().await;
            // The page may be closed by now.
            let _ = view.update(cx, |view, cx| {
                view.connections.read = Some(read.unwrap_or_else(|| Err(io::ErrorKind::Other.into())));
                cx.notify();
            });
        }));
    }

    fn clear_connections(&mut self, cx: &mut Context<Self>) {
        let Ok(clearing) = Backend::engine(cx).connections.clear() else {
            return window::tell("settings.connections.not_cleared", cx);
        };
        self.connections.work = Some(cx.spawn(async move |view, cx| {
            let is_clear = matches!(clearing.next().await, Some(Ok(())));
            // The page may be closed by now.
            let _ = view.update(cx, |view, cx| {
                if !is_clear {
                    window::tell("settings.connections.not_cleared", cx);
                }
                view.read_connections(cx);
            });
        }));
    }

    pub(super) fn known_devices(&self, cx: &mut Context<Self>) -> AnyElement {
        let devices = Backend::engine(cx).settings.read(|settings| settings.known_devices.clone());
        let muted = colors(cx).muted;
        if devices.is_empty() {
            return div().py(px(10.)).text_color(muted).child(t("settings.known_devices.none")).into_any_element();
        }
        let lines = devices.into_iter().rev().map(|KnownDevice { id, name, is_trusted }| {
            let about = div()
                .text_size(letters(12.5, cx))
                .text_color(muted)
                .font_weight(FontWeight::NORMAL)
                .child(t("settings.known_devices.trust"));
            let of = id.clone();
            let trust = switch(
                t_with("settings.known_devices.trust_name", &name),
                is_trusted,
                move |is_on, _, cx| {
                    let of = of.clone();
                    let trust = move |settings: &mut Settings| {
                        settings
                            .known_devices
                            .iter_mut()
                            .filter(|one| one.id == of)
                            .for_each(|one| one.is_trusted = is_on);
                    };
                    change_settings(trust, cx);
                },
                cx,
            );
            let forget = t_with("settings.known_devices.forget", &name);
            let forget = icon_button(SharedString::from(format!("forget-{id}")), "trash", forget)
                .debug_selector(|| "forget-device".into())
                .on_click(cx.listener(move |view, _, _, cx| view.forget_device(&id, cx)));
            let name = div().min_w_0().child(div().truncate().child(name)).child(about);
            row(name, div().flex().flex_none().items_center().gap(px(8.)).child(trust).child(forget))
        });
        div().children(lines).into_any_element()
    }

    fn forget_device(&mut self, id: &str, cx: &mut Context<Self>) {
        let Ok(forgetting) = Backend::engine(cx).sharing.forget(id) else {
            return window::tell("settings.known_devices.not_forgotten", cx);
        };
        // This PC no longer shows itself to that device.
        cx.defer(follow_changes);
        cx.spawn(async move |_, cx| {
            if forgetting.next().await.is_some() {
                cx.update(|cx| window::tell("settings.known_devices.not_forgotten", cx));
            }
        })
        .detach();
        cx.notify();
    }

    pub(super) fn connection_list(&self, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let note = |text: String, cx: &App| div().py(px(10.)).text_color(colors(cx).muted).child(text);
        let entries = match &self.connections.read {
            // It is here before anybody could read a word about it.
            None => return div().into_any_element(),
            Some(Err(_)) => return note(t("settings.connections.failed").into(), cx).into_any_element(),
            Some(Ok(entries)) if entries.is_empty() => {
                return message("network", t("settings.connections.none"), Vec::new(), cx)
                    .pt(px(36.))
                    .into_any_element();
            }
            Some(Ok(entries)) => entries,
        };
        let clear = button(Some("trash"), "settings.connections.clear", t("settings.connections.clear"), cx)
            .on_click(cx.listener(|view, _, _, cx| view.clear_connections(cx)));
        let (now, offset) = (SystemTime::now(), Backend::engine(cx).files.clock_offset());
        let lines = entries.iter().take(MOST).enumerate();
        let older = entries.len().saturating_sub(MOST);
        let older = (older > 0).then(|| note(t_with("settings.connections.more", number(older)), cx));
        div()
            .child(row(t(label), clear))
            .children(lines.map(|(at, entry)| line(at, entry, now, offset, cx)))
            .children(older)
            .into_any_element()
    }
}

fn line(at: usize, entry: &Entry, now: SystemTime, offset: i64, cx: &App) -> Stateful<Div> {
    let muted = colors(cx).muted;
    let purpose = t(match entry.purpose {
        Purpose::RemoteFiles => "settings.connections.remote_files",
        Purpose::Sharing => "settings.connections.sharing",
        Purpose::Nearby => "settings.connections.nearby",
        Purpose::Update => "settings.connections.update",
        Purpose::Other => "settings.connections.other",
    });
    let about = format!("{purpose}, {}", when(Some(entry.begun), now, offset));
    let much = [("settings.connections.sent", entry.sent), ("settings.connections.received", entry.received)];
    let much: Vec<_> =
        much.into_iter().filter(|(_, bytes)| *bytes > 0).map(|(key, bytes)| t_with(key, size(bytes))).collect();
    let much = match much.join(", ") {
        none if none.is_empty() && entry.is_open => t("settings.connections.open").into(),
        much => much,
    };
    div()
        .id(("connection", at))
        .role(Role::ListItem)
        .aria_label(format!("{}, {about}, {much}", entry.with))
        .min_h(px(46.))
        .flex()
        .items_center()
        .gap(px(12.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(entry.with.clone()))
                .child(div().truncate().text_size(letters(12.5, cx)).text_color(muted).child(about)),
        )
        .child(div().flex_none().text_size(letters(13., cx)).text_color(muted).child(much))
}
