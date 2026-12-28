//! The chips under the text box, the menu of filters, and the place to look in.
//!
//! None of them keeps anything. They change the text, and the text says which ones are on.

use std::{cell::Cell, rc::Rc};

use backend_core::{
    actions::{Keys, Shortcut},
    organise::ListKind,
    search::{Detail, Words, filter_value, with_filter},
};
use gpui::{
    App, Bounds, Context, Div, Entity, FontWeight, IntoElement, MouseButton, ParentElement, Styled, Window, div, point,
    prelude::*, px,
};
use gpui_component::ElementExt;

use super::{LookIn, Palette, results::Kind, view::HEAD};
use crate::{
    menus::{self, Menu, Row},
    tools,
    ui::{
        controls::{icon_button, pressable, quiet},
        icons::icon,
        text::{shortcut, t},
        theme::colors,
    },
};

/// The keys for the two buttons, see `Palette::file_key`.
const AS_FOLDER: Shortcut = Shortcut { ctrl: false, alt: true, shift: false, key: "enter" };
const SAVE: Shortcut = Shortcut { ctrl: true, alt: false, shift: false, key: "s" };

/// How wide a menu is.
const MENU: f32 = 300.;

/// What one filter can be set to: a text for the menu, and what is typed for it.
type Values = &'static [(&'static str, &'static str)];

/// The filters by what is typed for them, with their icons.
const FILTERS: [(&str, &str, &str, Values); 3] = [
    (
        "type",
        "shapes",
        "search.filter.type",
        &[
            ("search.filter.photo", "photo"),
            ("search.filter.music", "music"),
            ("search.filter.video", "video"),
            ("search.filter.document", "document"),
        ],
    ),
    (
        "changed",
        "clock",
        "search.filter.changed",
        &[
            ("search.filter.day", "day"),
            ("search.filter.week", "week"),
            ("search.filter.month", "month"),
            ("search.filter.year", "year"),
        ],
    ),
    (
        "size",
        "ruler",
        "search.filter.size",
        &[
            ("search.filter.small", "<1mb"),
            ("search.filter.medium", ">10mb"),
            ("search.filter.large", ">100mb"),
            ("search.filter.huge", ">1gb"),
        ],
    ),
];

impl Palette {
    /// Which kinds to list, and where to look for files.
    pub fn choices(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (has_apps, has_pages) = self.wanted(cx);
        let is_wanted = move |kind: &Kind| match kind {
            Kind::Apps => has_apps,
            Kind::Pages => has_pages,
            _ => true,
        };
        let words = Words::parse(&self.text);
        let is_inside = words.as_ref().is_some_and(|words| words.inside().is_some());
        let chosen = words.as_ref().and_then(Words::wanted).and_then(Kind::of);
        let kinds = [None].into_iter().chain(Kind::CHIPS.into_iter().filter(is_wanted).map(Some)).map(|kind| {
            let is_on = chosen == kind && !(is_inside && kind.is_none());
            chip(kind.map_or(t("search.all"), Kind::title), is_on, cx)
                .on_click(cx.listener(move |this, _, window, cx| this.show_only(kind, window, cx)))
        });
        let inside = chip(t("search.inside"), is_inside, cx)
            .aria_label(t("search.inside.label"))
            .debug_selector(|| "search-inside".into())
            .on_click(cx.listener(move |this, _, window, cx| this.look_inside_files(!is_inside, window, cx)));
        let is_on_disk = Kind::is_on_disk(words.as_ref());
        // At Home there is no folder, and only files are in a place.
        let place = (self.folder.is_some() && is_on_disk).then(|| self.place(cx));
        let filter = is_on_disk.then(|| self.filter_button(cx));
        div()
            .flex_none()
            .flex()
            .items_center()
            .min_h(px(HEAD - 70.))
            .gap(px(8.))
            .px(px(26.))
            .pb(px(6.))
            .child(div().flex().flex_1().min_w_0().overflow_hidden().gap(px(8.)).children(kinds).child(inside))
            .children(filter)
            .children(place)
    }

    /// What can be done with the whole search, once something was typed.
    pub fn whole_search(&self, cx: &Context<Self>) -> Option<Div> {
        self.to_save(cx)?;
        let with_keys = |label, keys: &Shortcut| format!("{label} ({})", shortcut(&Keys::from(*keys)));
        let open = icon_button("search-open", "folder-open", t("search.as_folder"))
            .debug_selector(|| "search-open".into())
            .tooltip(with_keys(t("search.as_folder"), &AS_FOLDER))
            .on_click(cx.listener(|this, _, window, cx| this.open_as_folder(window, cx)));
        let save = icon_button("search-save", "pin", t("search.save"))
            .debug_selector(|| "search-save".into())
            .tooltip(with_keys(t("search.save"), &SAVE))
            .on_click(cx.listener(|this, _, window, cx| this.save_search(window, cx)));
        Some(div().flex_none().flex().gap(px(4.)).child(open).child(save))
    }

    /// Says where files are looked for. Pressing it shows the other places.
    fn place(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (now, view) = (self.look_in(cx), cx.entity());
        let (muted, hovered) = (colors(cx).muted, colors(cx).raised);
        let name = t(now.name());
        let area = Rc::new(Cell::new(Bounds::default()));
        let drawn = area.clone();
        pressable("where", format!("{}, {name}", t("search.where")), cx)
            .h(px(32.))
            .flex_none()
            .px(px(8.))
            .mr(px(-8.))
            .gap(px(8.))
            .rounded(px(10.))
            .cursor_pointer()
            .hover(move |button| button.bg(hovered))
            .text_color(muted)
            .font_weight(FontWeight(560.))
            .child(icon(now.icon(), px(17.)).text_color(muted))
            .child(name)
            .child(icon("chevron-down", px(17.)).text_color(muted))
            .on_prepaint(move |bounds, _, _| drawn.set(bounds))
            .on_click(move |_, window, cx| {
                let row = |place: LookIn| {
                    let view = view.downgrade();
                    let look = move |window: &mut Window, cx: &mut App| {
                        // The window may be closing.
                        let _ = view.update(cx, |this, cx| this.look_at(place, window, cx));
                    };
                    Row::run(place.icon(), place.name(), look).checked(place == now)
                };
                let menu = Menu::new(vec![LookIn::ALL.into_iter().map(row).collect()]);
                // Inside the box: a click beside it would close it.
                let below = area.get().bottom_right() + point(px(-MENU), px(4.));
                menus::open(menu, below, view.read(cx).run.clone(), window, cx);
            })
    }

    /// Opens the menu of filters. It is coloured while one of them is on.
    fn filter_button(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let is_on = FILTERS.iter().any(|(key, ..)| filter_value(&self.text, key).is_some_and(|now| is_ours(key, &now)))
            || filter_value(&self.text, "tag").is_some()
            || Detail::ALL.iter().any(|detail| filter_value(&self.text, detail.key()).is_some());
        let color = if is_on { colors.accent_text } else { colors.muted };
        let (area, view) = (Rc::new(Cell::new(Bounds::default())), cx.entity());
        let drawn = area.clone();
        pressable("filter", t("search.filter"), cx)
            .debug_selector(|| "search-filter".into())
            .aria_toggled(is_on.into())
            .h(px(32.))
            .flex_none()
            .px(px(8.))
            .rounded(px(10.))
            .cursor_pointer()
            .hover(move |button| button.bg(colors.raised))
            .child(icon("filter", px(17.)).text_color(color))
            .on_prepaint(move |bounds, _, _| drawn.set(bounds))
            .on_click(move |_, window, cx| {
                let below = area.get().bottom_right() + point(px(-MENU), px(4.));
                let menu = filter_menu(&view, cx);
                menus::open(menu, below, view.read(cx).run.clone(), window, cx);
            })
    }
}

/// One menu for each filter, and one for what files say about themselves.
pub fn filter_menu(view: &Entity<Palette>, cx: &App) -> Menu {
    let text = view.read(cx).text.clone();
    let row = |label: &'static str, key: &'static str, value: Option<&'static str>| {
        let view = view.downgrade();
        let set = move |window: &mut Window, cx: &mut App| {
            // The window may be closing.
            let _ = view.update(cx, |this, cx| this.set_text(with_filter(&this.text, key, value), window, cx));
        };
        Row { icon: None, ..Row::run("", label, set) }
    };
    let filters = FILTERS.iter().map(|(key, icon, label, values)| {
        let now = filter_value(&text, key);
        let is_any = !now.as_ref().is_some_and(|now| is_ours(key, now));
        let any = row("search.filter.any", key, None).checked(is_any);
        let values = values.iter().map(|(label, value)| {
            let is_on = now.as_deref() == Some(*value);
            row(label, key, Some(value)).checked(is_on)
        });
        Row::sub(icon, label, Menu::new(vec![vec![any], values.collect()]))
    });
    let now = tools::now(cx);
    let tag = filter_value(&text, "tag");
    let tags = now.lists.iter().filter(|list| list.kind == ListKind::Tag).map(|list| {
        let (view, value) = (view.downgrade(), format!("\"{}\"", list.name));
        let set = move |window: &mut Window, cx: &mut App| {
            // The window may be closing.
            let _ = view.update(cx, |this, cx| {
                this.set_text(with_filter(&this.text, "tag", Some(&value)), window, cx);
            });
        };
        let is_on = tag.as_ref().is_some_and(|tag| *tag == list.name.to_ascii_lowercase());
        let row = Row { icon: None, name: Some(list.name.clone().into()), ..Row::run("", "tools.list", set) };
        row.checked(is_on)
    });
    let tags: Vec<Row> = tags.collect();
    let tags = (!tags.is_empty()).then(|| {
        let any = row("search.filter.any", "tag", None).checked(tag.is_none());
        Row::sub("tag-circle", "search.filter.tag", Menu::new(vec![vec![any], tags]))
    });
    let details = Detail::ALL.map(|detail| row(detail_name(detail), detail.key(), Some("")));
    let details = Row::sub("tag", "search.filter.details", Menu::new(vec![details.into()]));
    Menu::new(vec![filters.chain(tags).collect(), vec![details]])
}

/// Files and folders have chips of their own.
fn is_ours(key: &str, value: &str) -> bool {
    key != "type" || !matches!(value, "file" | "folder" | "app" | "setting")
}

fn detail_name(detail: Detail) -> &'static str {
    match detail {
        Detail::Title => "search.detail.title",
        Detail::Artist => "search.detail.artist",
        Detail::Album => "search.detail.album",
        Detail::Genre => "search.detail.genre",
        Detail::Author => "search.detail.author",
        Detail::Camera => "search.detail.camera",
        Detail::Taken => "search.detail.taken",
    }
}

/// A round button that is on or off.
fn chip(name: &'static str, is_on: bool, cx: &App) -> gpui::Stateful<Div> {
    let colors = colors(cx);
    pressable(name, name, cx)
        .aria_toggled(is_on.into())
        // The keyboard stays in the text box, so the search can go on.
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .h(px(32.))
        .flex_none()
        .px(px(13.))
        .rounded(px(16.))
        .cursor_pointer()
        .font_weight(FontWeight(560.))
        .bg(if is_on { colors.selected } else { quiet(cx) })
        .when(!is_on, |chip| chip.hover(move |chip| chip.bg(colors.line)))
        .child(name)
}
