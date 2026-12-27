//! Puts the page on screen. Every list here has a handful of rows, so all of them are drawn.

use std::{path::Path, rc::Rc, sync::Arc};

use backend_core::{items::ItemKind, navigation::Place};
use gpui::{
    ClickEvent, Context, Div, ElementId, FontWeight, Image, IntoElement, ParentElement, Render, Role, SharedString,
    Stateful, Styled, Window, div, img, prelude::*, px, relative,
};
use gpui_component::{
    Icon,
    button::{Button, ButtonVariants},
    menu::{ContextMenu, ContextMenuExt, DropdownMenu},
    scroll::ScrollableElement,
};

use super::{AppCard, DriveRow, HomeView, Item, menu::Target, message, words};
use crate::{
    app::Command,
    ui::{
        icons,
        text::{t, t_with},
        theme::{MONO, colors},
    },
};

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
        let note = div().text_size(px(13.)).text_color(colors(cx).muted).child(t("home.apps.note"));
        let cards =
            self.apps.iter().enumerate().map(|(place, app)| draw_app(app, self.icons.get(&app.id).cloned(), place, cx));
        section("home.apps", Some(note.into_any_element()), cx)
            .child(div().flex().flex_wrap().gap(px(10.)).px(px(12.)).children(cards))
    }

    fn draw_files(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let why = message::why(self, cx).into_any_element();
        let rows = self.files.iter().enumerate().map(|(place, file)| draw_file(file, place, cx));
        section("home.files", Some(why), cx).children(rows)
    }

    fn draw_folders(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let cards = self.folders.iter().enumerate().map(|(place, folder)| draw_folder(folder, place, cx));
        section("home.folders", None, cx).child(div().flex().flex_wrap().gap(px(10.)).px(px(12.)).children(cards))
    }

    fn draw_drives(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let rows = self.drives.iter().enumerate().map(|(place, row)| draw_drive(row, place, cx));
        section("home.drives", None, cx).children(rows)
    }

    /// In place of the files: a hint on the first day, or what went wrong.
    fn draw_notice(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let (title, text) = if self.is_unreadable {
            (None, t("home.error.read"))
        } else {
            (Some(t("home.first.title")), t("home.first.text"))
        };
        div()
            .debug_selector(|| "home-notice".into())
            .mx(px(12.))
            .p(px(20.))
            .flex()
            .items_center()
            .gap(px(16.))
            .border_1()
            .border_color(colors.line)
            .rounded(px(11.))
            .child(icons::folder(px(34.), cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .children(title.map(|title| div().font_weight(FontWeight::MEDIUM).child(title)))
                    .child(div().text_size(px(13.5)).text_color(colors.muted).child(text)),
            )
            .when(self.is_unreadable, |notice| {
                let retry = cx.listener(|view, _: &ClickEvent, _, cx| view.refresh(cx));
                notice.child(Button::new("home-retry").label(t("home.retry")).on_click(retry))
            })
    }
}

impl Render for HomeView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let has_items = !self.files.is_empty() || !self.folders.is_empty();
        let main = div()
            // The side column grows only when it has a line of its own.
            .flex_grow(1000.)
            .flex_basis(px(520.))
            .min_w_0()
            .pt(px(30.))
            .px(px(28.))
            .pb(px(28.))
            .flex()
            .flex_col()
            .gap(px(28.))
            .when(!self.apps.is_empty(), |main| main.child(self.draw_apps(cx)))
            // After hiding the last file this section stays, because the way back is in it.
            .when(!self.files.is_empty() || !self.hidden.is_empty(), |main| main.child(self.draw_files(cx)))
            .when(!self.folders.is_empty(), |main| main.child(self.draw_folders(cx)))
            .when((self.is_complete || self.is_unreadable) && !has_items, |main| main.child(self.draw_notice(cx)));
        let side = div()
            .flex_grow(1.)
            .flex_basis(px(316.))
            .min_w_0()
            .max_w(px(420.))
            .pt(px(30.))
            .px(px(16.))
            .pb(px(28.))
            .border_l_1()
            .border_color(colors(cx).line)
            .flex()
            .flex_col()
            .gap(px(26.))
            .child(self.draw_pins(cx))
            .child(self.draw_drives(cx));
        div()
            .id("home")
            .role(Role::Main)
            .aria_label(t("home.name"))
            .relative()
            .size_full()
            .text_size(px(14.))
            // On a narrow pane the side column goes below the main one.
            .child(div().size_full().flex().flex_wrap().child(main).child(side).overflow_y_scrollbar())
            .children(self.draw_message(cx))
    }
}

/// A titled part of the page. `end` stands at the right of the title.
pub(super) fn section(title: &'static str, end: Option<gpui::AnyElement>, cx: &Context<HomeView>) -> Stateful<Div> {
    let text = colors(cx).text;
    div().id(title).role(Role::Region).aria_label(t(title)).flex().flex_col().child(
        div()
            .flex()
            .items_center()
            .min_h(px(28.))
            .px(px(12.))
            .pb(px(8.))
            .text_color(text)
            .child(
                div()
                    .id("title")
                    .role(Role::Heading)
                    .aria_label(t(title))
                    .flex_1()
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t(title)),
            )
            .children(end),
    )
}

/// The part of a row that opens it, by pointer, Enter or Space.
pub(super) fn press(id: impl Into<ElementId>, label: SharedString, cx: &Context<HomeView>) -> Stateful<Div> {
    let focus = colors(cx).accent_text;
    let id = id.into();
    div()
        .debug_selector(|| id.to_string())
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .rounded(px(8.))
        .px(px(10.))
        .border_2()
        .border_color(gpui::transparent_black())
        .focus_visible(move |row| row.border_color(focus))
}

/// A row with its menu: a button at the end, and the same menu on a right-click or Shift+F10.
pub(super) fn row(
    id: impl Into<ElementId>,
    main: impl IntoElement,
    target: Target,
    cx: &Context<HomeView>,
) -> ContextMenu<Stateful<Div>> {
    let raised = colors(cx).raised;
    let button = menu_button(&target, cx);
    let (id, view) = (id.into(), cx.entity());
    div()
        .debug_selector(|| id.to_string())
        .id(id)
        .flex()
        .items_center()
        .rounded(px(9.))
        .pr(px(4.))
        .hover(move |row| row.bg(raised))
        .child(main)
        .child(button)
        .context_menu(move |menu, _, cx| target.fill(&view, menu, cx))
}

fn menu_button(target: &Target, cx: &Context<HomeView>) -> impl IntoElement + use<> {
    let (target, view) = (target.clone(), cx.entity());
    let label = t_with("home.menu", target.name());
    icon_button("menu", "more", label.into())
        .text_color(colors(cx).muted)
        .dropdown_menu_with_anchor(gpui::Anchor::TopRight, move |menu, _, cx| target.fill(&view, menu, cx))
}

/// A button with only an icon. `label` is for screen readers and the tooltip.
pub(super) fn icon_button(id: impl Into<ElementId>, icon: &'static str, label: SharedString) -> Button {
    let icon = Icon::empty().path(format!("icons/{icon}.svg"));
    Button::new(id).ghost().icon(icon).size(px(28.)).tooltip(label.clone()).accessibility_label(label)
}

fn draw_file(file: &Rc<Item>, place: usize, cx: &Context<HomeView>) -> impl IntoElement + use<> {
    let colors = colors(cx);
    let (path, kind) = (file.path.clone(), file.kind);
    let main = press(("home-file", place), format!("{}, {}, {}", file.name, file.reason, file.place).into(), cx)
        .h(px(52.))
        .gap(px(14.))
        .child(icons::file(words::color(&file.path, &colors), px(26.)))
        .child(
            div()
                .flex_1()
                .min_w(px(120.))
                .child(div().truncate().font_weight(FontWeight::MEDIUM).child(file.name.clone()))
                .child(
                    div()
                        .truncate()
                        .font_family(MONO)
                        .text_size(px(12.5))
                        .text_color(colors.muted)
                        .child(file.place.clone()),
                ),
        )
        .child(
            div()
                .flex_basis(px(210.))
                .min_w_0()
                .truncate()
                .text_size(px(13.))
                .text_color(colors.muted)
                .child(file.reason.clone()),
        )
        .child(
            div()
                .w(px(62.))
                .flex_none()
                .text_right()
                .font_family(MONO)
                .text_size(px(12.5))
                .text_color(colors.muted)
                .child(file.age.clone()),
        )
        .on_click(cx.listener(move |view, event, window, cx| view.click(&path, kind, event, window, cx)));
    row(("home-file-row", place), main, Target::Item(file.clone()), cx)
}

/// The border and size that app and folder cards share.
fn card(row: ContextMenu<Stateful<Div>>, width: f32, cx: &Context<HomeView>) -> ContextMenu<Stateful<Div>> {
    row.flex_grow(1.)
        .flex_basis(px(width))
        .max_w(px(width * 1.6))
        .border_1()
        .border_color(colors(cx).line)
        .rounded(px(11.))
}

fn draw_app(
    app: &Rc<AppCard>,
    icon: Option<Arc<Image>>,
    place: usize,
    cx: &Context<HomeView>,
) -> impl IntoElement + use<> {
    let colors = colors(cx);
    // Only to tell the cards apart, so any fixed order will do.
    let color = [colors.document, colors.video, colors.sheet, colors.image, colors.code, colors.archive][place % 6];
    let picture = match icon {
        Some(icon) => img(icon).size(px(34.)).flex_none().into_any_element(),
        None => div()
            .size(px(34.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(9.))
            .border(px(1.5))
            .border_color(color)
            .text_color(color)
            .text_size(px(16.))
            .font_weight(FontWeight::BOLD)
            .child(app.letter.clone())
            .into_any_element(),
    };
    let id = app.id.clone();
    let main = press(("home-app", place), format!("{}, {}", app.name, app.reason).into(), cx)
        .flex_col()
        .items_start()
        .gap(px(10.))
        .py(px(12.))
        .child(picture)
        .child(two_lines(&app.name, &app.reason, cx).w_full())
        .on_click(cx.listener(move |view, _, window, cx| view.send(Command::StartApp(id.clone()), window, cx)));
    let row = row(("home-app-row", place), main, Target::App(app.clone()), cx).items_start().pt(px(4.));
    card(row, 130., cx).bg(colors.panel)
}

fn draw_folder(folder: &Rc<Item>, place: usize, cx: &Context<HomeView>) -> impl IntoElement + use<> {
    let (path, kind) = (folder.path.clone(), folder.kind);
    let label = format!("{}, {}, {}", folder.name, folder.reason, folder.place);
    let main = press(("home-folder", place), label.into(), cx)
        .gap(px(12.))
        .py(px(10.))
        .child(icons::folder(px(20.), cx))
        .child(two_lines(&folder.name, &folder.reason, cx))
        .on_click(cx.listener(move |view, event, window, cx| view.click(&path, kind, event, window, cx)));
    let row = row(("home-folder-row", place), main, Target::Item(folder.clone()), cx);
    card(row, 220., cx)
}

fn two_lines(first: &SharedString, second: &SharedString, cx: &Context<HomeView>) -> Div {
    div()
        .min_w_0()
        .child(div().truncate().font_weight(FontWeight::MEDIUM).child(first.clone()))
        .child(div().truncate().text_size(px(12.5)).text_color(colors(cx).muted).child(second.clone()))
}

fn draw_drive(row: &DriveRow, place: usize, cx: &Context<HomeView>) -> impl IntoElement + use<> {
    let colors = colors(cx);
    let root = row.drive.root.clone();
    press(("home-drive", place), format!("{}, {}", row.name, row.space).into(), cx)
        .flex_none()
        .flex_col()
        .items_stretch()
        .gap(px(8.))
        .py(px(8.))
        .hover(move |row| row.bg(colors.raised))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .text_size(px(13.5))
                .child(icons::icon("drive", px(18.)).text_color(colors.muted))
                .child(div().flex_1().min_w_0().truncate().child(row.name.clone()))
                .child(div().font_family(MONO).text_size(px(12.5)).text_color(colors.muted).child(row.space.clone())),
        )
        // The empty bar keeps its place, so the page does not move when the drive answers.
        .child(
            div()
                .h(px(6.))
                .rounded(px(3.))
                .bg(colors.raised)
                .overflow_hidden()
                .children(row.used.map(|used| div().h_full().w(relative(used)).bg(colors.accent))),
        )
        .on_click(cx.listener(move |view, event, window, cx| {
            view.click(&root, ItemKind::Folder, event, window, cx);
        }))
}
