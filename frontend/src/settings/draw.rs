//! Draws the page: its head, the list of pages, and the groups with their settings.

use gpui::{
    AnyElement, App, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels, Render, Role,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use gpui_component::{ElementExt, input::Input};

use super::{
    PAGES, SettingsView, controls,
    options::{Control, Group, Part, Setting},
};
use crate::{
    app::is_portable,
    ui::{
        controls::{choice, pressable, quiet},
        icons::icon,
        text::t,
        theme::{colors, letters},
        touch,
    },
};

/// How much fits side by side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Room {
    /// The list of pages and two columns.
    Wide,
    Middle,
    /// Of the list only the icons are left.
    Narrow,
}

impl Room {
    pub fn of(width: Pixels) -> Self {
        match f32::from(width) {
            960.0.. => Self::Wide,
            620.0.. => Self::Middle,
            _ => Self::Narrow,
        }
    }
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if PAGES[self.page].title == "settings.search" {
            self.index_is_shown(cx);
        }
        let view = cx.weak_entity();
        div()
            .size_full()
            .flex()
            .flex_col()
            .text_color(colors(cx).text)
            .on_prepaint(move |bounds, _, cx| {
                // Larger letters need more room.
                let room = Room::of(bounds.size.width / f32::from(letters(1., cx)));
                // Drawn again only when the window got so much wider or narrower that the layout changes.
                if view.upgrade().is_some_and(|view| view.read(cx).room != room) {
                    let view = view.clone();
                    cx.defer(move |cx| {
                        let _ = view.update(cx, |view, cx| {
                            view.room = room;
                            cx.notify();
                        });
                    });
                }
            })
            .child(self.head(cx))
            .child(div().flex_1().min_h_0().flex().child(self.pages(cx)).child(self.content(cx)))
    }
}

impl SettingsView {
    fn head(&self, cx: &App) -> Div {
        let colors = colors(cx);
        div()
            .h(px(if self.is_alone { 68. } else { 58. }))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(16.))
            .pl(px(if self.is_alone { 24. } else { 14. }))
            .pr(px(14.))
            // In a split view the bar over the pane has the name.
            .when(self.is_alone, |head| {
                head.child(
                    div()
                        .id("settings-title")
                        .role(Role::Heading)
                        .aria_label(t("settings.title"))
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(letters(24., cx))
                        .font_weight(FontWeight(680.))
                        .child(t("settings.title")),
                )
            })
            .child(
                div()
                    .debug_selector(|| "settings-find".into())
                    .map(|find| if self.is_alone { find.w(px(250.)) } else { find.flex_1() })
                    .min_w(px(120.))
                    .h(px(touch::target(38.)))
                    .flex()
                    .items_center()
                    .px(px(12.))
                    .rounded(px(11.))
                    .bg(quiet(cx))
                    .child(
                        Input::new(&self.find)
                            .appearance(false)
                            .px_0()
                            .aria_label(t("settings.find"))
                            .prefix(icon("search", px(18.)).mr(px(4.)).text_color(colors.muted)),
                    ),
            )
    }

    fn pages(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let is_narrow = self.room == Room::Narrow;
        let entries = PAGES.iter().enumerate().map(|(number, page)| {
            let is_open = number == self.page && self.wanted.is_empty();
            pressable(page.title, t(page.title), cx)
                .debug_selector(|| page.title.into())
                .role(Role::Tab)
                .aria_selected(is_open)
                .h(px(40.))
                .flex_none()
                .px(px(14.))
                .gap(px(12.))
                .rounded(px(11.))
                .cursor_pointer()
                .font_weight(FontWeight(if is_open { 640. } else { 500. }))
                .when(is_open, |entry| entry.bg(colors.selected))
                .child(icon(page.icon, px(20.)).text_color(if is_open { colors.accent_text } else { colors.text }))
                .when(!is_narrow, |entry| entry.child(div().min_w_0().truncate().child(t(page.title))))
                .on_click(cx.listener(move |view, _, window, cx| view.go(number, window, cx)))
        });
        div()
            .id("settings-pages")
            .role(Role::TabList)
            .aria_label(t("settings.sections"))
            .w(if is_narrow { px(66.) } else { letters(226., cx) })
            .flex_none()
            .pt(px(4.))
            .pl(px(14.))
            .flex()
            .flex_col()
            .gap(px(3.))
            .overflow_y_scroll()
            .children(entries)
    }

    fn content(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let page = PAGES[self.page];
        let (title, columns) = if self.wanted.is_empty() {
            let columns = page.columns.map(|groups| {
                let groups: Vec<_> = groups.iter().filter_map(|group| self.group(group, cx)).collect();
                column(groups)
            });
            let two = if self.room == Room::Wide {
                div().flex().gap(px(56.)).children(columns)
            } else {
                div().flex().flex_col().gap(px(26.)).children(columns)
            };
            (t(page.title), two)
        } else {
            (t("settings.find"), column(self.found(cx)))
        };
        let side = if self.room == Room::Narrow { px(16.) } else { px(40.) };
        div()
            // Each page has its own place, so none opens half scrolled.
            .id(("settings-content", if self.wanted.is_empty() { self.page } else { PAGES.len() }))
            .debug_selector(|| "settings-content".into())
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .pl(side)
            .pr(px(if self.room == Room::Narrow { 16. } else { 30. }))
            .pb(px(26.))
            .text_size(letters(15., cx))
            .child(
                div()
                    .id("settings-page-title")
                    .role(Role::Heading)
                    .aria_label(title)
                    .pt(px(8.))
                    .pb(px(18.))
                    .text_size(letters(20., cx))
                    .font_weight(FontWeight(680.))
                    .child(title),
            )
            .child(columns)
    }

    /// The settings of all pages that match, under the names of their pages.
    fn found(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (mut found, is_portable) = (Vec::new(), is_portable(cx));
        for page in PAGES {
            let groups = page.columns.into_iter().flatten();
            let rows: Vec<_> = groups
                .flat_map(|group| group.rows)
                .filter(|row| row.is_about(&self.wanted) && row.is_offered(is_portable))
                .collect();
            if !rows.is_empty() {
                let rows = rows.into_iter().filter_map(|row| self.setting(row, cx)).collect();
                // Rows of two pages may have the same words, and their ids are made of these.
                found.push(div().id(page.title).child(titled(t(page.title), rows, cx)).into_any_element());
            }
        }
        if found.is_empty() {
            let none = div().text_color(colors(cx).muted).child(t("settings.found_none"));
            found.push(none.into_any_element());
        }
        found
    }

    /// `None` when nothing of it is offered here.
    fn group(&self, group: &'static Group, cx: &mut Context<Self>) -> Option<AnyElement> {
        let is_portable = is_portable(cx);
        let rows: Vec<_> = group
            .rows
            .iter()
            .filter(|row| row.is_offered(is_portable))
            .filter_map(|row| self.setting(row, cx))
            .collect();
        (!rows.is_empty()).then(|| titled(t(group.title), rows, cx))
    }

    fn setting(&self, setting: &'static Setting, cx: &mut Context<Self>) -> Option<AnyElement> {
        let label = setting.label;
        let control = match &setting.control {
            Control::Switch(read, write) => {
                let (write, view) = (*write, cx.weak_entity());
                let change = move |is_on, _: &mut Window, cx: &mut App| {
                    // The page may be closed by now.
                    let _ = view.update(cx, |view, cx| view.change(move |settings| write(settings, is_on), cx));
                };
                controls::switch(t(label), read(&self.now), change, cx).into_any_element()
            }
            Control::Choice(picks) => {
                let now = picks.iter().position(|pick| (pick.is_chosen)(&self.now));
                let values = picks.iter().enumerate().map(|(number, pick)| (number, pick.label));
                let view = cx.weak_entity();
                let choose = move |number: usize, _: &mut Window, cx: &mut App| {
                    let _ = view.update(cx, |view, cx| view.change(picks[number].choose, cx));
                };
                choice(label, now, values, choose, cx).into_any_element()
            }
            Control::List(picks) => controls::list(label, picks, &self.now, cx).into_any_element(),
            Control::Slider(range) => controls::slider(self, label, range, cx).into_any_element(),
            Control::Accent => controls::dots(self.now.accent, cx).into_any_element(),
            Control::Part(part) => return self.part(*part, label, cx),
        };
        let name = div().debug_selector(|| format!("name-{}", t(label))).child(t(label));
        let is_slider = matches!(&setting.control, Control::Slider(_));
        // A short name leaves more room for a wide control. Beside sliders all names are equally wide.
        let least = if is_slider { SLIDER_NAME } else { (9. * t(label).chars().count() as f32).min(NAME) };
        let line = line(name, letters(least, cx), control);
        Some(line.when(is_slider, |line| line.flex_nowrap()).into_any_element())
    }

    fn part(&self, part: Part, label: &'static str, cx: &mut Context<Self>) -> Option<AnyElement> {
        match part {
            Part::Sample => Some(self.sample(cx)),
            Part::Drives => self.index_drives(cx),
            Part::IndexState => Some(self.index_state(cx)),
            Part::TextFolders => Some(self.text_folders(label, cx)),
            Part::TextIndex => Some(self.text_index_state(cx)),
            Part::Explore => self.explore(cx),
            Part::Extensions => Some(self.extensions(label, cx)),
            Part::Scripts => Some(self.scripts(label, cx)),
            Part::AddOns => self.add_on_list(cx),
            Part::Never => Some(self.never_list(label, cx)),
            Part::Summon => Some(self.summon(label, cx)),
            Part::Shortcuts => Some(self.shortcut_list(label, cx)),
            Part::Keys(area) => Some(self.action_keys(area, cx)),
            Part::ResetKeys => self.reset_keys(label, cx),
            Part::Toolbar => Some(self.toolbar(label, cx)),
            Part::HomeParts => Some(self.home_list(cx)),
            Part::FromExplorer => Some(self.explorer_import(label, cx)),
            Part::OwnTheme => Some(self.own_theme(label, cx)),
            Part::Carry => Some(self.carry(label, cx)),
            Part::SharedFolder => Some(self.shared_folder(label, cx)),
            Part::Editor => Some(self.editor(label, cx)),
            Part::KnownDevices => Some(self.known_devices(cx)),
            Part::Connections => Some(self.connection_list(label, cx)),
            Part::Takeover => Some(self.main_app(label, cx)),
            Part::AutoPlay => Some(self.autoplay(label, cx)),
            Part::PhotoFolders => Some(self.photo_folders(label, cx)),
            Part::ImportFolder => Some(self.import_folder(label, cx)),
            Part::Quit => Some(self.quit(label, cx)),
            Part::Version => Some(self.version(label, cx)),
            Part::DailyLook => self.daily_look(label, cx),
            Part::SettingsFile => Some(self.settings_file(label, cx)),
            Part::Diagnostics => Some(self.diagnostics(label, cx)),
            Part::Reset => Some(self.reset_all(label, cx)),
        }
    }
}

/// The least room for a name beside a switch or a button.
const NAME: f32 = 110.;
/// So that all sliders of a column are equally long. The longest single word fits.
const SLIDER_NAME: f32 = 112.;

/// A name with its control at the right. A long name goes to a second line beside it, and a wide control below it.
pub fn row(name: impl IntoElement, control: impl IntoElement) -> Div {
    line(name, px(NAME), control)
}

fn line(name: impl IntoElement, least: Pixels, control: impl IntoElement) -> Div {
    div()
        .min_h(px(46.))
        .py(px(2.))
        .flex()
        .flex_wrap()
        .items_center()
        .justify_end()
        .gap_x(px(16.))
        .gap_y(px(4.))
        .font_weight(FontWeight(500.))
        .child(div().flex_1().min_w(least).child(name))
        .child(control)
}

fn column(groups: Vec<AnyElement>) -> Div {
    div().flex_1().min_w_0().flex().flex_col().gap(px(26.)).children(groups)
}

fn titled(title: &'static str, rows: Vec<AnyElement>, cx: &App) -> AnyElement {
    let title = (!title.is_empty()).then(|| {
        div()
            .pb(px(4.))
            .text_size(letters(13., cx))
            .font_weight(FontWeight(640.))
            .text_color(colors(cx).muted)
            .child(title)
    });
    div().children(title).children(rows).into_any_element()
}
