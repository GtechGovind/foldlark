//! How the Ctrl K box looks: the text box, the chips, the list with its state, and the line below.

use backend_core::search::{Inside, Words};
use backend_engine::search::State;
use gpui::{
    AnyElement, App, Context, FontWeight, IntoElement, KeyDownEvent, ParentElement, Pixels, Render, Role, SharedString,
    Styled, Window, canvas, div, prelude::*, px,
};
use gpui_component::{
    ActiveTheme, FocusTrapElement,
    input::{Enter, Escape, Input, MoveDown, MovePageDown, MovePageUp, MoveUp},
    live_region::LiveRegion,
    scroll::Scrollbar,
    v_virtual_list,
};

use super::{LookIn, Palette, results::Kind};
use crate::{
    app::{Backend, Command},
    ui::{
        controls::{component_icon, pressable, text_button},
        icons::icon,
        motion,
        text::{number, t, t_with},
        theme::{colors, letters, shadow, sizes},
    },
};

/// How far the box is from the top and the bottom of the window.
const TOP: f32 = 84.;
const BOTTOM: f32 = 40.;
const WIDTH: f32 = 960.;
/// Without the part beside the list.
const NARROW: f32 = 760.;
/// Everything in the box that is not the list.
pub const HEAD: f32 = 108.;
/// The part beside the list needs as much, so the box does not jump from result to result.
pub const DETAILS_HEIGHT: f32 = 414.;
/// Below the last result.
const PADDING: f32 = 14.;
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
        let room = window.viewport_size();
        // Before anything is typed there is nothing to tell about.
        let details = (room.width >= WIDE && !self.text.is_empty()).then(|| self.details(cx)).flatten();
        let hidden_name = self.selected().map_or(SharedString::default(), |choice| choice.name().to_owned().into());
        let top = px(TOP).min(room.height * 0.1);
        let foot = self.foot(cx);
        let most = room.height - top - px(BOTTOM).min(top) - px(HEAD) - if foot.is_some() { px(42.) } else { px(0.) };
        let tall = match (self.rows.is_empty(), details.is_some()) {
            (true, _) => px(240.),
            (_, true) => (self.tall + px(PADDING)).max(px(DETAILS_HEIGHT)),
            (_, false) => self.tall + px(PADDING),
        };
        let the_box = div()
            .debug_selector(|| "search-box".into())
            // Always the same, so that nothing moves when there is something to tell.
            .w(px(if room.width >= WIDE { WIDTH } else { NARROW }))
            .max_w_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(colors.panel)
            .rounded(px(22.))
            .shadow(shadow(true, cx))
            .text_size(px(sizes(cx).text))
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| this.key(cx, |this, cx| this.step(-1, cx))))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| this.key(cx, |this, cx| this.step(1, cx))))
            .capture_action(cx.listener(|this, _: &MovePageUp, _, cx| this.key(cx, |this, cx| this.step(-PAGE, cx))))
            .capture_action(cx.listener(|this, _: &MovePageDown, _, cx| this.key(cx, |this, cx| this.step(PAGE, cx))))
            .capture_action(cx.listener(|this, enter: &Enter, window, cx| {
                this.key(cx, |this, cx| this.enter(enter.secondary, window, cx));
            }))
            .capture_action(cx.listener(|this, _: &Escape, window, cx| this.key(cx, |this, cx| this.close(window, cx))))
            .capture_key_down(cx.listener(Self::file_key))
            // For when a button of the box has the keyboard.
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.key(cx, |this, cx| this.close(window, cx));
                }
            }))
            // A click beside a control leaves the keyboard in the text box.
            .on_any_mouse_down(|_, window, _| window.prevent_default())
            .on_mouse_down_out(cx.listener(|this, _, window, cx| this.close(window, cx)))
            .child(self.text_box(cx))
            .child(self.choices(cx))
            .child(
                div()
                    .h(tall.min(most).max(px(0.)))
                    .flex_none()
                    .flex()
                    .child(self.list_of_results(cx))
                    .children(details),
            )
            .children(foot)
            // The text box keeps the keyboard, so a screen reader is told which result is selected.
            .child(LiveRegion::new("selected-result", hidden_name).absolute().size_0().overflow_hidden())
            .child(LiveRegion::new("search-status", self.status()).absolute().size_0().overflow_hidden())
            .focus_trap("palette", &self.trap)
            .role(Role::Search)
            .aria_label(t("search.label"));
        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .justify_center()
            .items_start()
            .px(px(12.))
            .pt(top)
            .bg(cx.theme().overlay)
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

    /// Keys that do something with the selected file. Space belongs to the text until the arrows were used.
    fn file_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (key, held) = (&event.keystroke.key, event.keystroke.modifiers);
        if key == "s" && held.control && !held.shift && !held.alt {
            return self.key(cx, |this, cx| this.save_search(window, cx));
        }
        if key == "enter" && held.alt && !held.control && !held.shift {
            return self.key(cx, |this, cx| this.open_as_folder(window, cx));
        }
        let command = match key.as_str() {
            "space" if self.moved && !held.modified() && !event.is_held && self.has_text_focus(window, cx) => {
                Command::Preview
            }
            "c" if held.control && held.shift && !held.alt => Command::CopyPath,
            _ => return,
        };
        if let Some(path) = self.selected_path() {
            cx.stop_propagation();
            self.finish(command(path), window, cx);
        }
    }

    fn has_text_focus(&self, window: &Window, cx: &App) -> bool {
        use gpui::Focusable;
        self.input.focus_handle(cx).is_focused(window)
    }

    fn text_box(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        div()
            .h(px(70.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(16.))
            .px(px(26.))
            .child(icon("search", px(26.)).text_color(colors.accent_text))
            .child(
                Input::new(&self.input)
                    .appearance(false)
                    .flex_1()
                    .h(px(44.))
                    .px_0()
                    .text_size(letters(22., cx))
                    // Room for the lower part of letters such as g.
                    .line_height(letters(32., cx))
                    .font_weight(FontWeight(560.))
                    .aria_label(t("search.label")),
            )
            .children(self.whole_search(cx))
            .child(
                pressable("close", t("search.esc"), cx)
                    .px(px(6.))
                    .mr(px(-6.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .text_color(colors.muted)
                    .child(t("window.key.escape"))
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            )
    }

    fn list_of_results(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let list = div().id("results").role(Role::ListBox).aria_label(t("search.results"));
        let list = list.relative().flex_1().min_w_0().px(px(12.));
        if self.rows.is_empty() {
            return list.children(self.nothing(cx));
        }
        let rows = v_virtual_list(cx.entity(), "rows", self.heights.clone(), |this, on_screen, window, cx| {
            this.load_icons(on_screen.clone(), cx);
            this.draw_rows(on_screen, window, cx)
        });
        list.child(rows.track_scroll(&self.scroll).size_full())
            .child(div().absolute().inset_0().child(Scrollbar::vertical(&self.scroll)))
    }

    /// In place of the list, when there is none.
    fn nothing(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let muted = colors(cx).muted;
        let words = Words::parse(&self.text);
        // Until it takes long enough to show placeholders, nothing is said.
        if words.is_some() && self.is_searching() {
            return None;
        }
        let title: SharedString = match (self.message, &self.mistake, &words) {
            (Some(message), ..) => t(message).into(),
            (None, Some(mistake), _) => mistake.clone(),
            (None, None, Some(words)) => nothing_like(words, self.text.trim()),
            (None, None, None) => t("search.type").into(),
        };
        let everywhere = cx.listener(|this, _, window, cx| this.look_at(LookIn::Everywhere, window, cx));
        let is_begun = words.as_ref().is_some_and(|words| !is_empty_inside(words));
        let can_widen = is_begun && Kind::is_on_disk(words.as_ref()) && self.look_in(cx) != LookIn::Everywhere;
        let block = div()
            .debug_selector(|| "search-nothing".into())
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10.))
            .pt(px(48.))
            .px(px(20.))
            .child(icon("search-x", px(34.)).text_color(muted))
            .child(
                div().max_w_full().text_center().text_size(letters(17., cx)).font_weight(FontWeight(660.)).child(title),
            )
            .when(can_widen, |block| {
                let button = text_button("everywhere", t("search.look_everywhere"), false, cx);
                block.child(button.mt(px(8.)).icon(component_icon("drive")).on_click(everywhere))
            });
        Some(block.into_any_element())
    }

    /// Below the list while it is not complete, or when something has to be told.
    fn foot(&self, cx: &Context<Self>) -> Option<AnyElement> {
        // With no result, the message stands in the middle.
        let has_rows = !self.rows.is_empty();
        let message = self.message.map(|message| t(message).into()).or(self.mistake.clone()).filter(|_| has_rows);
        let reading = (self.is_searching() && self.is_slow).then(|| self.reading()).flatten();
        let is_reading = reading.is_some();
        let text = message.or(reading).or_else(|| self.passed_over()).or_else(|| self.windows_is_silent(cx))?;
        let colors = colors(cx);
        let stop = pressable("stop", t("search.stop"), cx)
            .px(px(8.))
            .rounded(px(8.))
            .cursor_pointer()
            .text_color(colors.accent_text)
            .font_weight(FontWeight(620.))
            .child(t("search.stop"))
            .on_click(cx.listener(|this, _, _, cx| this.stop(cx)));
        let foot = div()
            .h(px(42.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(26.))
            .border_t_1()
            .border_color(colors.line)
            .text_color(colors.muted)
            .when(is_reading, |foot| foot.child(motion::spinner(16., cx)))
            .child(div().flex_1().min_w_0().truncate().child(text))
            .when(is_reading, |foot| foot.child(stop));
        Some(foot.into_any_element())
    }

    fn reading(&self) -> Option<SharedString> {
        match self.files_state {
            Some(State::ReadingDrives) => Some(t("search.reading_drives").into()),
            Some(State::ReadingFolders) => Some(t("search.reading_folders").into()),
            Some(State::ReadingFiles) => {
                let read = self.inside_files.as_ref().map_or(0, |inside| inside.looked.read);
                Some(t_with("search.reading_files", number(read as usize)).into())
            }
            _ => None,
        }
    }

    /// Says after a search inside files what is missing in the results.
    pub fn passed_over(&self) -> Option<SharedString> {
        let inside = self.inside_files.as_ref().filter(|_| !self.is_searching())?;
        match (inside.is_cut, inside.looked.skipped) {
            (true, _) => Some(t("search.cut").into()),
            (_, 0) => None,
            (_, 1) => Some(t("search.passed_over.one").into()),
            (_, skipped) => Some(t_with("search.passed_over.many", number(skipped as usize)).into()),
        }
    }

    /// The user chose Windows Search, and it does not answer.
    fn windows_is_silent(&self, cx: &Context<Self>) -> Option<SharedString> {
        let is_silent = !self.text.is_empty() && Backend::engine(cx).search.is_windows_silent();
        is_silent.then(|| t("search.windows_silent").into())
    }

    /// What a screen reader is told when it changes.
    fn status(&self) -> SharedString {
        match (self.message, self.reading(), self.total) {
            (Some(message), ..) => t(message).into(),
            _ if self.mistake.is_some() => self.mistake.clone().unwrap_or_default(),
            (_, Some(reading), _) => reading,
            (.., 0) => SharedString::default(),
            (.., 1) => t("search.found.one").into(),
            (.., total) => t_with("search.found.many", number(total)).into(),
        }
    }
}

/// `text:` with nothing behind it yet.
fn is_empty_inside(words: &Words) -> bool {
    words.details().is_empty() && words.inside().is_some_and(Inside::is_empty)
}

/// What to say when nothing was found.
fn nothing_like(words: &Words, typed: &str) -> SharedString {
    if is_empty_inside(words) {
        return t("search.type_inside").into();
    }
    match words.inside() {
        Some(Inside::Words(inside)) if !inside.is_empty() => t_with("search.nothing_inside", inside.join(" ")).into(),
        Some(Inside::Pattern(pattern)) if !pattern.is_empty() => t_with("search.nothing_inside", pattern).into(),
        _ if !words.is_plain() => t("search.nothing_fits").into(),
        _ => t_with("search.nothing", typed).into(),
    }
}
