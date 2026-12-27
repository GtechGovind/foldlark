//! How the Ctrl K box looks.

use std::{ops::Range, path::Path};

use backend_core::search::Words;
use backend_engine::search::State;
use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, HighlightStyle, IntoElement, ParentElement, Pixels, Render, Rgba,
    Role, SharedString, Styled, StyledText, Window, canvas, div, prelude::*, px,
};
use gpui_component::{
    FocusTrapElement, Selectable,
    button::{Button, ButtonVariants},
    input::{Enter, Escape, Input, MoveDown, MovePageDown, MovePageUp, MoveUp},
    live_region::LiveRegion,
    scroll::Scrollbar,
    v_virtual_list,
};

use super::{
    LookIn, Palette,
    results::{Choice, Kind, Row},
    words::{marks, reason_key, shortcut},
};
use crate::ui::{
    icons,
    text::{t, t_with},
    theme::{Colors, MONO, colors},
};

pub const TITLE: Pixels = px(32.);
pub const ROW: Pixels = px(52.);
/// The tabs and the window's own buttons stay free.
const TITLE_BAR: Pixels = px(44.);
/// Page Up and Page Down move by this many results.
const PAGE: isize = 8;
/// Below this width of the window there is no room beside the list.
const WIDE: Pixels = px(900.);

impl Render for Palette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.is_open() {
            return div().into_any_element();
        }
        let colors = colors(cx);
        let opening = self.opening.take();
        let wide = window.viewport_size().width >= WIDE;
        let hidden_name = self.selected().map_or(SharedString::default(), |choice| choice.name().to_owned().into());
        let the_box = div()
            .w_full()
            .max_w(px(1080.))
            .h(px(690.))
            .max_h_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(colors.panel)
            .border_1()
            .border_color(colors.line)
            .rounded(px(16.))
            .shadow_2xl()
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| this.key(cx, |this, cx| this.step(-1, cx))))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| this.key(cx, |this, cx| this.step(1, cx))))
            .capture_action(cx.listener(|this, _: &MovePageUp, _, cx| this.key(cx, |this, cx| this.step(-PAGE, cx))))
            .capture_action(cx.listener(|this, _: &MovePageDown, _, cx| this.key(cx, |this, cx| this.step(PAGE, cx))))
            .capture_action(cx.listener(|this, enter: &Enter, window, cx| {
                this.key(cx, |this, cx| this.enter(enter.secondary, window, cx));
            }))
            .capture_action(cx.listener(|this, _: &Escape, window, cx| this.key(cx, |this, cx| this.close(window, cx))))
            // For when a button of the box has the keyboard.
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.key(cx, |this, cx| this.close(window, cx));
                }
            }))
            // A click beside a control leaves the keyboard in the text box.
            .on_any_mouse_down(|_, window, _| window.prevent_default())
            .on_mouse_down_out(cx.listener(|this, _, window, cx| this.close(window, cx)))
            .child(self.text_box(&colors, cx))
            .child(self.choices(&colors, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(self.list_of_results(&colors, cx))
                    .children(wide.then(|| self.details(&colors, cx)).flatten()),
            )
            .child(self.status(&colors))
            // The text box keeps the keyboard, so a screen reader is told which result is selected.
            .child(LiveRegion::new("selected-result", hidden_name).absolute().size_0().overflow_hidden())
            .focus_trap("palette", &self.trap)
            .role(Role::Search)
            .aria_label(t("search.label"));
        div()
            .absolute()
            .top(TITLE_BAR)
            .left_0()
            .right_0()
            .bottom_0()
            .occlude()
            .flex()
            .justify_center()
            .px(px(if wide { 40. } else { 12. }))
            .py(px(if wide { 34. } else { 8. }))
            .bg(Rgba { a: 0.6, ..colors.background })
            .child(the_box)
            // Painted last, so the time includes everything above.
            .children(opening.map(|job| canvas(|_, _, _| (), move |_, (), _, _| job.done(None)).size_0().absolute()))
            .into_any_element()
    }
}

impl Palette {
    /// Handles a key here, so the text box and the window do not see it.
    fn key(&mut self, cx: &mut Context<Self>, act: impl FnOnce(&mut Self, &mut Context<Self>)) {
        cx.stop_propagation();
        act(self, cx);
    }

    fn text_box(&self, colors: &Colors, cx: &Context<Self>) -> impl IntoElement {
        div()
            .h(px(70.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(14.))
            .px(px(22.))
            .border_b_1()
            .border_color(colors.line)
            .child(icons::icon("search", px(22.)).text_color(colors.accent_text))
            .child(
                Input::new(&self.input)
                    .appearance(false)
                    .flex_1()
                    .h(px(44.))
                    .px_0()
                    .text_size(px(22.))
                    .font_weight(FontWeight::MEDIUM)
                    .aria_label(t("search.label")),
            )
            .child(
                Button::new("close")
                    .ghost()
                    .h(px(28.))
                    .accessibility_label(t("search.close"))
                    .child(key_text(t("search.key.escape"), colors))
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            )
    }

    /// Which kinds to list, and where to look for files.
    fn choices(&self, colors: &Colors, cx: &Context<Self>) -> impl IntoElement {
        let kinds = [None].into_iter().chain(Kind::ALL.map(Some)).map(|kind| {
            let name = kind.map_or(t("search.all"), Kind::title);
            chip(name, self.only == kind, colors).on_click(cx.listener(move |this, _, window, cx| {
                this.only = kind;
                this.search(window, cx);
            }))
        });
        let look_in = self.look_in(cx);
        let places = [
            (LookIn::Folder, "search.in.folder"),
            (LookIn::Below, "search.in.below"),
            (LookIn::Drive, "search.in.drive"),
            (LookIn::Everywhere, "search.in.everywhere"),
        ];
        // At Home there is no folder, and only files are in a place.
        let has_places = self.folder.is_some() && matches!(self.only, None | Some(Kind::Files));
        let places = places.into_iter().filter(|_| has_places).map(|(place, name)| {
            chip(t(name), look_in == place, colors).on_click(cx.listener(move |this, _, window, cx| {
                this.look_in = Some(place);
                // They may be from outside the new place.
                this.files.clear();
                this.search(window, cx);
            }))
        });
        div()
            .flex_none()
            .flex()
            .flex_wrap()
            .justify_between()
            .gap(px(8.))
            .px(px(20.))
            .py(px(13.))
            .border_b_1()
            .border_color(colors.line)
            .child(div().flex().flex_wrap().gap(px(8.)).children(kinds))
            .child(div().flex().flex_wrap().gap(px(8.)).children(places))
    }

    fn list_of_results(&self, colors: &Colors, cx: &mut Context<Self>) -> impl IntoElement {
        let empty = match (self.rows.is_empty(), Words::parse(&self.text), self.files_state) {
            (false, ..) => None,
            (true, None, _) => Some("search.type"),
            // Other groups are searched at once, so they need no answer.
            (true, Some(_), None) if self.search_job.is_some() => Some("search.searching"),
            (true, Some(_), None | Some(State::Complete)) => Some("search.nothing"),
            (true, ..) => Some("search.searching"),
        };
        let rows = v_virtual_list(cx.entity(), "rows", self.heights.clone(), |this, on_screen, _, cx| {
            this.load_icons(on_screen.clone(), cx);
            this.draw_rows(on_screen, cx)
        });
        div()
            .id("results")
            .role(Role::ListBox)
            .aria_label(t("search.results"))
            .relative()
            .flex_1()
            .min_w_0()
            .p(px(10.))
            .map(|list| match empty {
                Some(text) => list.child(div().px(px(14.)).py(px(24.)).text_color(colors.muted).child(t(text))),
                None => list
                    .child(rows.track_scroll(&self.scroll).size_full())
                    .child(div().absolute().inset_0().child(Scrollbar::vertical(&self.scroll))),
            })
    }

    fn draw_rows(&self, on_screen: Range<usize>, cx: &Context<Self>) -> Vec<AnyElement> {
        let colors = colors(cx);
        let draw = |at: usize| match self.rows.get(at)? {
            Row::Title(kind) => Some(title(*kind, &colors).into_any_element()),
            Row::Choice(choice) => Some(self.draw_choice(at == self.selected, choice, &colors, cx).into_any_element()),
        };
        on_screen.filter_map(draw).collect()
    }

    fn draw_choice(&self, selected: bool, choice: &Choice, colors: &Colors, cx: &Context<Self>) -> impl IntoElement {
        let mark = HighlightStyle {
            color: Some(colors.accent_text.into()),
            font_weight: Some(FontWeight::BOLD),
            ..HighlightStyle::default()
        };
        let name: SharedString = choice.name().to_owned().into();
        let marked = marks(&name, &self.text).into_iter().map(|part| (part, mark));
        let (detail, keys): (Option<SharedString>, _) = match choice {
            Choice::Command(action, needs) => (needs.map(|needs| t(reason_key(needs)).into()), action.shortcut),
            Choice::File(found) => (Some(folder_of(&found.path).into()), None),
            Choice::App(_) | Choice::Page(_) => (None, None),
        };
        let keys = keys.map(|keys| shortcut(&keys));
        let (clicked, blocked, raised) = (choice.clone(), choice.is_blocked(), colors.raised);
        div()
            // Not its place in the list: results may move while the mouse button is down.
            .id(choice.key())
            .role(Role::ListBoxOption)
            .aria_label(name.clone())
            .aria_selected(selected)
            .when_some(detail.clone(), |row, detail| row.aria_description(detail))
            .when_some(keys.clone(), |row, keys| row.aria_keyshortcuts(keys))
            .w_full()
            .h(ROW)
            .flex()
            .items_center()
            .gap(px(14.))
            .px(px(14.))
            .rounded(px(9.))
            .when(selected, |row| row.bg(colors.selected))
            .when(!selected, |row| row.hover(|row| row.bg(raised)))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.choose(clicked.clone(), event.modifiers().control, window, cx);
            }))
            .child(self.picture_of(choice, px(24.), colors, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .when(blocked, |text| text.text_color(colors.muted))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(14.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(StyledText::new(name).with_highlights(marked)),
                    )
                    .children(
                        detail
                            .map(|detail| div().truncate().text_size(px(12.5)).text_color(colors.muted).child(detail)),
                    ),
            )
            .children(keys.map(|keys| key_text(keys, colors)))
    }

    /// The line at the bottom, also read out when it changes.
    fn status(&self, colors: &Colors) -> impl IntoElement {
        let text: SharedString = match (self.message, self.files_state, self.total) {
            (Some(message), ..) => t(message).into(),
            (_, Some(State::ReadingDrives), _) => t("search.reading_drives").into(),
            (_, Some(State::ReadingFolders), _) => t("search.reading_folders").into(),
            (.., 0) => SharedString::default(),
            (.., 1) => t("search.found.one").into(),
            (.., total) => t_with("search.found.many", total).into(),
        };
        LiveRegion::new("search-status", text)
            .h(px(32.))
            .flex_none()
            .flex()
            .items_center()
            .px(px(24.))
            .border_t_1()
            .border_color(colors.line)
            .text_size(px(12.5))
            .text_color(colors.muted)
    }
}

fn title(kind: Kind, colors: &Colors) -> Div {
    div()
        .w_full()
        .h(TITLE)
        .flex()
        .items_end()
        .px(px(14.))
        .pb(px(5.))
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(colors.muted)
        .child(kind.title())
}

fn chip(name: &'static str, on: bool, colors: &Colors) -> Button {
    Button::new(name)
        .label(name)
        .selected(on)
        .toggled(on)
        .h(px(32.))
        .px(px(13.))
        .rounded(px(16.))
        .text_size(px(13.))
        .text_color(colors.text)
        .border_color(if on { colors.accent } else { colors.line })
        .bg(if on { colors.selected } else { colors.panel })
}

/// A key as it is written on the keyboard, in a thin frame.
pub fn key_text(keys: impl Into<SharedString>, colors: &Colors) -> Div {
    div()
        .flex_none()
        .px(px(6.))
        .py(px(1.))
        .border_1()
        .border_color(colors.line)
        .rounded(px(5.))
        .font_family(MONO)
        .font_weight(FontWeight::NORMAL)
        .text_size(px(12.))
        .text_color(colors.muted)
        .child(keys.into())
}

fn folder_of(path: &Path) -> String {
    path.parent().unwrap_or(path).to_string_lossy().into_owned()
}
