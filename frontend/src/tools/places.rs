//! Network, Libraries and the Control Panel. What is a folder opens here, everything else in File Explorer.

use std::path::PathBuf;

use backend_core::navigation::{Place, Tool};
use backend_engine::{
    Running,
    places::{PlaceEvent, PlaceItem},
};
use gpui::{
    AnyElement, ClickEvent, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Task, Window, div, prelude::FluentBuilder, px, uniform_list,
};

use super::page::{INSIDE, arrows, message, page, waiting};
use crate::{
    app::{Backend, Command, Run},
    ui::{
        controls::{component_icon, icon_button, pressable, text_button},
        icons::{self, icon},
        text::t,
        theme::colors,
        touch,
    },
};

const ROW: f32 = 48.;

enum State {
    /// More may come.
    Reading,
    Ready,
    Failed(&'static str),
}

pub struct PlacesView {
    tool: Tool,
    run: Run,
    /// Without a split view. The pane says it when it draws the page.
    pub(super) is_alone: bool,
    items: Vec<PlaceItem>,
    state: State,
    /// Dropping it ends the work.
    reading: Task<()>,
}

impl PlacesView {
    pub fn new(tool: Tool, run: Run, cx: &mut Context<Self>) -> Self {
        let mut view =
            Self { tool, run, is_alone: true, items: Vec::new(), state: State::Reading, reading: Task::ready(()) };
        view.read(cx);
        view
    }

    /// Also for F5.
    pub(super) fn read(&mut self, cx: &mut Context<Self>) {
        (self.items, self.state) = (Vec::new(), State::Reading);
        match Backend::engine(cx).places.list(&self.tool) {
            Ok(events) => self.follow(events, cx),
            Err(_) => self.state = State::Failed("tools.failed"),
        }
        cx.notify();
    }

    fn follow(&mut self, events: Running<PlaceEvent>, cx: &mut Context<Self>) {
        self.reading = cx.spawn(async move |view, cx| {
            while let Some(event) = events.next().await {
                if view.update(cx, |view, cx| view.take(event, cx)).is_err() {
                    return;
                }
            }
        });
    }

    fn take(&mut self, event: PlaceEvent, cx: &mut Context<Self>) {
        match event {
            PlaceEvent::Items(items) => {
                self.items.extend(items);
                self.items.sort_by_cached_key(|item| item.name.to_lowercase());
            }
            PlaceEvent::Done => self.state = State::Ready,
            PlaceEvent::Failed(_) => self.state = State::Failed("tools.places.failed"),
        }
        cx.notify();
    }

    fn open(&self, item: &PlaceItem, in_new_tab: bool, window: &mut Window, cx: &mut Context<Self>) {
        let command = match &item.path {
            Some(folder) if in_new_tab => Command::GoInNewTab(Place::Folder(folder.clone())),
            Some(folder) => Command::Go(Place::Folder(folder.clone())),
            None => Command::ShowInExplorer(PathBuf::from(&item.address)),
        };
        self.send(command, window, cx);
    }

    fn send(&self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        let run = self.run.clone();
        // The window reads this page while it runs a command, so it must not be busy with this click.
        window.defer(cx, move |window, cx| run(command, window, cx));
    }

    fn row(&self, at: usize, item: &PlaceItem, cx: &mut Context<Self>) -> AnyElement {
        let colors = colors(cx);
        let (name, opened) = (SharedString::from(&item.name), item.clone());
        let elsewhere = item.path.is_none().then(|| t("tools.places.elsewhere"));
        let label = match elsewhere {
            Some(elsewhere) => format!("{name}, {elsewhere}").into(),
            None => name.clone(),
        };
        let sign = match (&self.tool, &item.path) {
            (Tool::Network, _) => icon("monitor", px(22.)).text_color(colors.muted).into_any_element(),
            (Tool::Libraries, _) | (_, Some(_)) => icons::folder(px(26.), cx).into_any_element(),
            (_, None) => icon("gear", px(20.)).text_color(colors.muted).into_any_element(),
        };
        pressable(("place", at), label, cx)
            .debug_selector(|| format!("place-{at}"))
            .w_full()
            .h(px(touch::target(ROW)))
            .px(px(INSIDE - 1.))
            .gap(px(12.))
            .rounded(px(10.))
            .cursor_pointer()
            .hover(move |row| row.bg(colors.raised))
            .child(div().w(px(28.)).flex_none().flex().justify_center().child(sign))
            .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight(540.)).child(name))
            .on_click(cx.listener(move |view, event: &ClickEvent, window, cx| {
                view.open(&opened, event.modifiers().secondary(cx), window, cx);
            }))
            .into_any_element()
    }

    /// Reads it again, and leads to File Explorer when it cannot be shown here.
    fn buttons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let again = icon_button("place-again", "refresh", t("tools.places.again"))
            .on_click(cx.listener(|view, _, _, cx| view.read(cx)))
            .into_any_element();
        let elsewhere = Backend::engine(cx).places.address(&self.tool).map(|address| {
            text_button("place-explorer", t("tools.places.explorer"), false, cx)
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.send(Command::ShowInExplorer(address.clone()), window, cx);
                }))
                .into_any_element()
        });
        let connect = (self.tool == Tool::Network).then(|| {
            text_button("map-drive", t("tools.network.connect"), false, cx)
                .on_click(cx.listener(|view, _, window, cx| view.send(Command::MapDrive(None), window, cx)))
                .into_any_element()
        });
        [connect, elsewhere, Some(again)].into_iter().flatten().collect()
    }
}

impl Render for PlacesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = arrows(page(&self.tool, self.is_alone, self.buttons(cx), cx));
        let is_empty = self.items.is_empty();
        let sign = super::pages::icon(&self.tool);
        let note = match self.state {
            State::Reading => None,
            State::Failed(key) => Some(message(sign, t(key), Vec::new(), cx)),
            State::Ready if is_empty && self.tool == Tool::Network => {
                let again = text_button("network-again", t("tools.look_again"), false, cx)
                    .icon(component_icon("refresh"))
                    .on_click(cx.listener(|view, _, _, cx| view.read(cx)));
                Some(message(sign, t("tools.network.none"), vec![again], cx))
            }
            State::Ready if is_empty => Some(message(sign, t("tools.places.none"), Vec::new(), cx)),
            State::Ready => None,
        };
        let looking = if self.tool == Tool::Network { "tools.network.looking" } else { "tools.places.looking" };
        let is_waiting = is_empty && matches!(self.state, State::Reading);
        let rows = cx.processor(|view, rows: std::ops::Range<usize>, _: &mut Window, cx| {
            let items = view.items.clone();
            // The list may be shorter than when it was measured.
            rows.filter_map(|at| Some(view.row(at, items.get(at)?, cx))).collect::<Vec<_>>()
        });
        page.children(note)
            .when(is_waiting, |page| page.child(waiting(looking, cx)))
            .when(!is_empty, |page| page.child(uniform_list("places", self.items.len(), rows).flex_1().min_h(px(96.))))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/tools/places.rs"]
mod tests;
