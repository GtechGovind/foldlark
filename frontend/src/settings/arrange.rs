//! Lists the user puts in order: the buttons above the files, and the parts of Home.

use backend_core::{
    actions::ACTIONS,
    settings::{HomePart, Settings, Tool, home_parts, tools},
};
use gpui::{
    AnyElement, App, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use super::{
    SettingsView,
    controls::{button, switch},
    draw::row,
};
use crate::{
    menus::{self, Menu, Row},
    search::sign_of,
    ui::{
        controls::icon_button,
        icons::icon,
        text::{t, t_with},
    },
};

/// The name and icon of a button above the files.
fn about(tool: Tool) -> (&'static str, &'static str) {
    match tool {
        Tool::Action(id) => (id.action().name, sign_of(id)),
        Tool::Arrange => ("window.tool.arrange", "sort"),
        Tool::New => ("window.tool.new", "plus"),
        Tool::Gap => ("settings.toolbar.gap", "more"),
    }
}

impl SettingsView {
    pub(super) fn toolbar(&self, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        // The file may name buttons that only another version has. They stay where they are.
        let names = self.now.toolbar.iter().enumerate();
        let known: Vec<(usize, Tool)> =
            names.filter_map(|(at, name)| Some((at, *tools(std::slice::from_ref(name)).first()?))).collect();
        let rows: Vec<_> = known
            .iter()
            .enumerate()
            .map(|(place, (at, tool))| {
                let (at, (name, sign)) = (*at, about(*tool));
                let before = place.checked_sub(1).map(|place| known[place].0);
                let after = known.get(place + 1).map(|(at, _)| *at);
                let remove = icon_button(("remove", at), "close", t_with("settings.toolbar.remove", t(name))).on_click(
                    cx.listener(move |view, _, _, cx| {
                        view.change(
                            move |new| {
                                if at < new.toolbar.len() {
                                    new.toolbar.remove(at);
                                }
                            },
                            cx,
                        );
                    }),
                );
                let swap = |to: usize| {
                    move |new: &mut Settings| {
                        if at.max(to) < new.toolbar.len() {
                            new.toolbar.swap(at, to);
                        }
                    }
                };
                let move_it = self.movers(["tool-up", "tool-down"], at, name, before.map(swap), after.map(swap), cx);
                line(sign, name).debug_selector(|| format!("tool-{}", tool.name())).child(move_it).child(remove)
            })
            .collect();
        let add = button(Some("plus"), "settings.toolbar.add", t("settings.toolbar.add"), cx).on_click(cx.listener(
            |view, event: &gpui::ClickEvent, window, cx| {
                let menu = view.tools_to_add(cx);
                menus::open(menu, event.position(), view.run.clone(), window, cx);
            },
        ));
        let usual = (self.now.toolbar != Settings::default().toolbar).then(|| {
            button(None, "settings.toolbar.usual", t("settings.toolbar.usual"), cx).on_click(
                cx.listener(|view, _, _, cx| view.change(|new| new.toolbar = Settings::default().toolbar, cx)),
            )
        });
        let buttons = div().flex().flex_wrap().gap(px(8.)).children(usual).child(add);
        div().children(rows).child(row(t(label), buttons)).into_any_element()
    }

    /// What is not above the files yet. A gap can be there more than once.
    fn tools_to_add(&self, cx: &mut Context<Self>) -> Menu {
        let there = tools(&self.now.toolbar);
        let view = cx.weak_entity();
        let row = |tool: Tool| {
            let ((name, sign), view) = (about(tool), view.clone());
            Row::run(sign, name, move |_: &mut Window, cx: &mut App| {
                // The page may be closed by now.
                let _ = view.update(cx, |view, cx| view.change(move |new| new.toolbar.push(tool.name().into()), cx));
            })
        };
        let special = [Tool::Gap, Tool::Arrange, Tool::New].into_iter();
        let special = special.filter(|tool| *tool == Tool::Gap || !there.contains(tool)).map(row).collect();
        let actions = ACTIONS.iter().map(|action| Tool::Action(action.id));
        Menu::new(vec![special, actions.filter(|tool| !there.contains(tool)).map(row).collect()])
    }

    pub(super) fn home_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let parts = home_parts(&self.now.home_order);
        let rows = parts.iter().enumerate().map(|(at, part)| {
            let part = *part;
            let name = home_name(part);
            let view = cx.weak_entity();
            let change = move |is_on, _: &mut Window, cx: &mut App| {
                let _ = view.update(cx, |view, cx| view.change(move |new| *field(new, part) = is_on, cx));
            };
            let swap = |to: usize| move |new: &mut Settings| new.home_order = moved(&new.home_order, at, to);
            let before = at.checked_sub(1).map(swap);
            let after = (at + 1 < parts.len()).then(|| swap(at + 1));
            div()
                .min_h(px(46.))
                .flex()
                .items_center()
                .gap(px(12.))
                .font_weight(FontWeight(500.))
                .child(div().flex_1().min_w_0().child(t(name)))
                .child(self.movers(["home-up", "home-down"], at, name, before, after, cx))
                .child(switch(t(name), *field(&mut self.now.clone(), part), change, cx))
        });
        div().children(rows.collect::<Vec<_>>()).into_any_element()
    }

    /// Two buttons that move a line. At an end one of them does nothing and is grey.
    fn movers<F: Fn(&mut Settings) + Copy + Send + 'static>(
        &self,
        // The search shows several lists at once, so each has names of its own for its buttons.
        [id_up, id_down]: [&'static str; 2],
        at: usize,
        name: &'static str,
        up: Option<F>,
        down: Option<F>,
        cx: &mut Context<Self>,
    ) -> Div {
        use gpui_component::Disableable;
        let mover = |id, sign, label, change: Option<F>| {
            icon_button((id, at), sign, t_with(label, t(name))).disabled(change.is_none()).on_click(cx.listener(
                move |view, _, _, cx| {
                    if let Some(change) = change {
                        view.change(change, cx);
                    }
                },
            ))
        };
        let (up, down) =
            (mover(id_up, "up", "settings.move_up", up), mover(id_down, "down", "settings.move_down", down));
        div().flex().flex_none().child(up).child(down)
    }
}

fn line(sign: &'static str, name: &'static str) -> Div {
    div()
        .min_h(px(40.))
        .flex()
        .items_center()
        .gap(px(6.))
        .font_weight(FontWeight(500.))
        .child(icon(sign, px(18.)).mr(px(8.)))
        .child(div().flex_1().min_w_0().truncate().child(t(name)))
}

fn field(settings: &mut Settings, part: HomePart) -> &mut bool {
    match part {
        HomePart::Continue => &mut settings.home_continue,
        HomePart::Apps => &mut settings.home_apps,
        HomePart::Devices => &mut settings.home_devices,
        HomePart::Together => &mut settings.home_together,
        HomePart::Downloads => &mut settings.home_downloads,
        HomePart::Drives => &mut settings.home_drives,
        HomePart::Recent => &mut settings.home_recent,
    }
}

pub fn home_name(part: HomePart) -> &'static str {
    match part {
        HomePart::Continue => "settings.home_continue",
        HomePart::Apps => "settings.home_apps",
        HomePart::Devices => "settings.home_devices",
        HomePart::Together => "settings.home_together",
        HomePart::Downloads => "settings.home_downloads",
        HomePart::Drives => "settings.home_drives",
        HomePart::Recent => "settings.home_recent",
    }
}

/// The order with one part in another place. Names of another version come last and are kept.
fn moved(names: &[String], from: usize, to: usize) -> Vec<String> {
    let mut parts = home_parts(names);
    if from.max(to) < parts.len() {
        parts.swap(from, to);
    }
    let known: Vec<String> = parts.iter().map(|part| part.name().to_string()).collect();
    let unknown = names.iter().filter(|name| !known.contains(name)).cloned();
    known.iter().cloned().chain(unknown).collect()
}

#[cfg(test)]
#[path = "../../tests/unit/settings/arrange.rs"]
mod tests;
