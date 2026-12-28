//! Puts the page on screen. Every list here has a handful of rows, so all of them are drawn.

use std::path::Path;

use backend_core::{items::ItemKind, navigation::Place, settings::HomePart};
use gpui::{
    App, ClickEvent, Context, Div, FontWeight, IntoElement, MouseButton, ParentElement, Render, Role, SharedString,
    Stateful, Styled, Window, div, prelude::*, px, relative,
};
use gpui_component::scroll::ScrollableElement;

use super::{
    APPS, CARD_CORNERS, CARDS, HomeView, Parts,
    menu::Target,
    parts::{draw_app, draw_card, draw_drive, draw_row},
};
use crate::{
    app::Command,
    ui::{
        controls::text_button,
        icons::icon,
        language,
        motion::waiting,
        text::t,
        theme::{colors, letters, sizes},
    },
};

/// Narrower cards and apps go on to the next line.
const CARD: f32 = 200.;
const APP: f32 = 180.;
const DRIVE: f32 = 220.;

impl HomeView {
    pub(super) fn send(&self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        let run = self.run.clone();
        // The window reads this page while it runs a command, so it must not be busy with this click.
        window.defer(cx, move |window, cx| run(command, window, cx));
    }

    pub(super) fn open(&self, path: &Path, kind: ItemKind, window: &mut Window, cx: &mut Context<Self>) {
        let command = match kind {
            ItemKind::Folder => Command::Go(Place::Folder(path.into())),
            ItemKind::File => Command::Open(vec![path.into()]),
        };
        self.send(command, window, cx);
    }

    /// With Ctrl a folder opens in a new tab, as everywhere in the app.
    pub(super) fn click(
        &self,
        path: &Path,
        kind: ItemKind,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if kind == ItemKind::Folder && event.modifiers().secondary(cx) {
            self.send(Command::GoInNewTab(Place::Folder(path.into())), window, cx);
        } else {
            self.open(path, kind, window, cx);
        }
    }

    fn draw_apps(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let apps = self.apps.iter().enumerate();
        let apps = apps.map(|(place, app)| draw_app(app, self.icons.get(&app.id).cloned(), place, cx));
        section("home.apps", cx).child(line_of(20., apps, APPS, APP).pt(px(10.)))
    }

    fn draw_cards(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let cards = self.cards.iter().enumerate().map(|(place, (item, cover))| draw_card(item, cover, place, cx));
        section("home.continue", cx).child(line_of(28., cards, CARDS, CARD))
    }

    fn draw_recent(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        section("home.recent", cx)
            .children(self.recent.iter().enumerate().map(|(place, item)| draw_row("home-recent", item, place, cx)))
    }

    fn draw_downloads(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let rows = self.downloads.iter().enumerate().map(|(place, download)| self.draw_download(download, place, cx));
        section("home.downloads", cx).children(rows)
    }

    fn draw_drives(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let drives = self.drives.iter().enumerate().map(|(place, row)| draw_drive(self, row, place, cx));
        section("home.drives", cx).child(line_of(16., drives, CARDS, DRIVE).pt(px(12.)))
    }

    fn draw_first_day(cx: &Context<Self>) -> impl IntoElement + use<> {
        div()
            .debug_selector(|| "home-first".into())
            .text_size(px(sizes(cx).text + 1.))
            .text_color(colors(cx).muted)
            .child(t("home.first"))
    }

    /// What went wrong, in place of the page.
    fn draw_problem(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let retry = cx.listener(|view, _: &ClickEvent, _, cx| view.refresh(cx));
        div()
            .debug_selector(|| "home-problem".into())
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10.))
            .pt(px(120.))
            .child(icon("alert", px(40.)).text_color(colors(cx).muted))
            .child(
                div()
                    .max_w(px(300.))
                    .text_center()
                    .text_size(letters(16., cx))
                    .font_weight(FontWeight(640.))
                    .child(t("home.error.read")),
            )
            .child(div().pt(px(8.)).child(text_button("home-retry", t("home.retry"), false, cx).on_click(retry)))
    }

    /// Soft shapes where the page will be.
    fn draw_waiting(&self, parts: &Parts, cx: &Context<Self>) -> impl IntoElement + use<> {
        let line = colors(cx).line;
        let bone = move |width: f32, height: f32| div().h(px(height)).w(relative(width)).rounded(px(6.)).bg(line);
        let cards = (0..CARDS).map(|_| {
            div()
                .child(div().h(px(150.)).rounded(px(CARD_CORNERS)).bg(line))
                .child(div().pt(px(14.)).flex().flex_col().gap(px(9.)).child(bone(0.6, 12.)).child(bone(0.4, 10.)))
        });
        let rows = [0.46, 0.3, 0.38, 0.55].map(|width| {
            div()
                .h(px(40.))
                .flex()
                .items_center()
                .gap(px(14.))
                .child(div().w(px(28.)).h(px(26.)).flex_none().rounded(px(7.)).bg(line))
                .child(div().flex_1().child(bone(width, 11.)))
        });
        let page = div()
            .debug_selector(|| "home-waiting".into())
            .flex()
            .flex_col()
            .gap(px(30.))
            .when(parts.cards, |page| {
                page.child(section("home.continue", cx).child(line_of(28., cards, CARDS, CARD).pt(px(10.))))
            })
            .when(parts.recent, |page| page.child(section("home.recent", cx).children(rows)));
        waiting(page, "home-waiting")
    }
}

impl Render for HomeView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The settings can change while this page is behind another tab.
        if self.parts != Parts::wanted(cx) {
            self.follow_parts(cx);
            self.arrange(cx);
        }
        if self.language != language::now() {
            self.follow_language(cx);
        }
        let is_empty = self.files.is_empty() && self.folders.is_empty();
        let apps = self.parts.apps && !self.apps.is_empty();
        let parts = self.parts.order.iter().map(|part| match part {
            HomePart::Continue => (!self.cards.is_empty()).then(|| self.draw_cards(cx).into_any_element()),
            HomePart::Apps => apps.then(|| self.draw_apps(cx).into_any_element()),
            HomePart::Devices => {
                (self.parts.devices && self.has_devices()).then(|| self.draw_devices(cx).into_any_element())
            }
            HomePart::Together => {
                (self.parts.together && !self.groups.is_empty()).then(|| self.draw_groups(cx).into_any_element())
            }
            HomePart::Downloads => (!self.downloads.is_empty()).then(|| self.draw_downloads(cx).into_any_element()),
            HomePart::Drives => (!self.drives.is_empty()).then(|| self.draw_drives(cx).into_any_element()),
            HomePart::Recent => (!self.recent.is_empty()).then(|| self.draw_recent(cx).into_any_element()),
        });
        let page = div()
            .px(px(32.))
            .py(px(26.))
            .flex()
            .flex_col()
            .gap(px(30.))
            .children(parts.flatten())
            .when(self.is_first_day(), |page| page.child(Self::draw_first_day(cx)))
            .when(self.is_unreadable, |page| page.child(self.draw_problem(cx)))
            .when(is_empty && self.is_slow && !self.is_complete && !self.is_unreadable, |page| {
                page.child(self.draw_waiting(&self.parts, cx))
            });
        let view = cx.entity();
        div()
            .id("home")
            .role(Role::Main)
            .aria_label(t("home.name"))
            .relative()
            .size_full()
            .text_size(px(sizes(cx).text))
            .child(div().size_full().child(page).overflow_y_scrollbar())
            .children(self.draw_message(cx))
            .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                Target::Page.open(&view, event.position, window, cx);
            })
    }
}

/// A titled part of the page.
fn section(title: &'static str, cx: &App) -> Stateful<Div> {
    titled(t(title), cx)
}

pub(super) fn titled(title: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let title = title.into();
    div().id(title.clone()).role(Role::Region).aria_label(title.clone()).flex().flex_col().child(
        div()
            .id("title")
            .role(Role::Heading)
            .aria_label(title.clone())
            .h(px(30.))
            .flex()
            .items_center()
            .text_size(letters(17., cx))
            .font_weight(FontWeight(660.))
            .child(title),
    )
}

/// Things of the same width beside each other: `most` of them, or as many as are at least `least` wide.
pub(super) fn line_of<E: IntoElement>(gap: f32, things: impl Iterator<Item = E>, most: usize, least: f32) -> Div {
    // A little less than their share, so that the gaps have room too. They grow into what is left.
    let share = relative(0.9 / most as f32);
    let room = move || div().flex_grow(1.).flex_basis(share).min_w(px(least));
    div()
        .flex()
        .flex_wrap()
        .gap_x(px(gap))
        // The gap between lines belongs to the things, so a line of nothing takes no room.
        .mb(px(-gap))
        .children(things.map(|thing| room().pb(px(gap)).child(thing)))
        // Without these, a few in the last line would be wider than those above.
        .children((1..most).map(|_| room().h_0()))
}
