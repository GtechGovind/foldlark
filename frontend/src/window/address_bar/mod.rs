//! Typing a path. The box takes the place of the head, and offers the folders that fit.

pub(in crate::window) mod copied;
mod menu;
mod offers;

use backend_core::navigation::{Place, Tool};
use backend_engine::places::Target;
use gpui::{
    AnyElement, AppContext, Context, Entity, Focusable, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Styled, Subscription, Task, Window, div, px,
};
use gpui_component::input::{Input, InputEvent, InputState};

use crate::window::{MainWindow, address_bar::menu::PlaceMenu, going::Step, words};
use crate::{
    app::Backend,
    ui::{
        icons::icon,
        text::t,
        theme::{colors, letters},
        touch,
    },
};
use offers::{Offers, Row};

pub struct AddressBar {
    pub(super) input: Entity<InputState>,
    typing: Option<Typing>,
    /// Finds out where the typed text leads. Dropping it cancels the look.
    looking: Option<Task<()>>,
    offers: Offers,
    /// The folders beside a part, or those that a long line leaves out.
    pub places: Option<PlaceMenu>,
    _events: [Subscription; 2],
}

/// What the box is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Typing {
    Path,
    /// Pieces of the name of a folder that was visited.
    Visited,
}

impl AddressBar {
    pub fn new(window: &mut Window, cx: &mut Context<MainWindow>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(t("window.address.example")));
        let typed = cx.subscribe_in(&input, window, |this, input, event, window, cx| match event {
            InputEvent::PressEnter { .. } => {
                let rows = this.offered(cx);
                let is_visited = this.address.typing == Some(Typing::Visited);
                // A terminal comes first, and so does the folder that fits best. Of paths, the typed one counts.
                let first = matches!(rows.first(), Some(Row::Terminal(_))) || is_visited;
                match this.address.offers.chosen.or(first.then_some(0)).and_then(|at| rows.into_iter().nth(at)) {
                    Some(row) => this.choose_offer(row, window, cx),
                    None if is_visited => this.tell("window.address.none_visited", window, cx),
                    None => this.go_to_typed(input.read(cx).value().to_string(), window, cx),
                }
            }
            InputEvent::Change if this.address.is_typing() => this.suggest(cx),
            _ => {}
        });
        let (this, box_focus) = (cx.weak_entity(), input.read(cx).focus_handle(cx));
        // Tab would go to the next control instead.
        let tab = cx.intercept_keystrokes(move |event, window, cx| {
            let is_tab = event.keystroke.key == "tab" && !event.keystroke.modifiers.modified();
            if is_tab && box_focus.is_focused(window) {
                // The window may be closing.
                let is_written = this.update(cx, |this, cx| this.write_chosen(window, cx)).unwrap_or(false);
                if is_written {
                    cx.stop_propagation();
                }
            }
        });
        let offers = Offers::default();
        Self { input, typing: None, looking: None, offers, places: None, _events: [typed, tab] }
    }

    /// In the language of now.
    pub fn name_box(&self, window: &mut Window, cx: &mut Context<MainWindow>) {
        self.input.update(cx, |input, cx| input.set_placeholder(t("window.address.example"), window, cx));
    }

    pub fn is_typing(&self) -> bool {
        self.typing.is_some()
    }

    pub(super) fn typing(&self) -> Option<Typing> {
        self.typing
    }

    /// Shows the name again.
    pub fn stop(&mut self) {
        (self.typing, self.looking, self.places) = (None, None, None);
        self.offers = Offers::default();
    }
}

/// A page by the name it has on screen.
fn place_named(text: &str) -> Option<Place> {
    const PLACES: [Place; 7] = [
        Place::Home,
        Place::RecycleBin,
        Place::Settings,
        Place::Tool(Tool::ThisPc),
        Place::Tool(Tool::Network),
        Place::Tool(Tool::Libraries),
        Place::Tool(Tool::ControlPanel),
    ];
    let text = text.trim().to_lowercase();
    PLACES.into_iter().find(|place| words::place_name(place, &[]).to_lowercase() == text)
}

impl MainWindow {
    /// Turns the head into a text box.
    pub(in crate::window) fn edit_address(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.open_folder().map(|folder| folder.to_string_lossy().into_owned());
        self.type_in(Typing::Path, path.unwrap_or_default(), window, cx);
    }

    /// The same box finds a visited folder by pieces of its name.
    pub(in crate::window) fn find_visited(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.type_in(Typing::Visited, String::new(), window, cx);
        self.read_visited(cx);
    }

    fn type_in(&mut self, typing: Typing, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.close_fan(cx);
        self.address.stop();
        self.address.typing = Some(typing);
        let example = match typing {
            Typing::Path => "window.address.example",
            Typing::Visited => "window.address.visited",
        };
        self.address.input.update(cx, |input, cx| {
            input.set_placeholder(t(example), window, cx);
            input.set_value(text, window, cx);
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        if typing == Typing::Path {
            self.look_for_copied(cx);
        }
        cx.notify();
    }

    pub(super) fn go_to_typed(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        // The desktop has no page, but Windows knows its folder.
        let is_desktop = text.trim().eq_ignore_ascii_case(t("window.desktop"));
        let named = place_named(&text);
        let text = if is_desktop { "shell:Desktop".into() } else { text };
        let Ok(find) = Backend::engine(cx).places.find(text, self.open_folder()) else {
            return self.tell("window.busy", window, cx);
        };
        self.address.looking = Some(cx.spawn_in(window, async move |this, cx| {
            let Some(target) = find.next().await else { return };
            // The window may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| {
                // A folder here with the name of a page comes first.
                let target = match (target, named) {
                    (Target::Gone | Target::NotAPlace, Some(place)) => Target::Page(place),
                    (target, _) => target,
                };
                match target {
                    Target::Page(place) => this.go_to(Step::To(place), window, cx),
                    Target::Folder(path) => this.go_to(Step::To(Place::Folder(path)), window, cx),
                    Target::File(path) => this.reveal(&path, window, cx),
                    Target::Explorer(place) => this.show_in_explorer(place, window, cx),
                    // The text stays, so a small mistake can be corrected.
                    Target::Gone => return this.tell("window.address.missing", window, cx),
                    Target::NotAPlace => return this.tell("window.address.not_a_path", window, cx),
                }
                this.stop_typing(window, cx);
            });
        }));
    }

    pub(in crate::window) fn stop_typing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.address.stop();
        self.focus_pane(window, cx);
        cx.notify();
    }

    /// Escape ends it, and the arrows choose.
    fn address_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.offered(cx);
        let chosen = &mut self.address.offers.chosen;
        match event.keystroke.key.as_str() {
            "escape" => self.stop_typing(window, cx),
            "down" if !shown.is_empty() => *chosen = Some(chosen.map_or(0, |at| (at + 1) % shown.len())),
            "up" if !shown.is_empty() => {
                *chosen = Some(chosen.map_or(shown.len() - 1, |at| (at + shown.len() - 1) % shown.len()));
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// Writes the chosen line, or the first. The box then holds a path, so the folders inside it come next.
    fn write_chosen(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let at = self.address.offers.chosen.unwrap_or(0);
        let Some(text) = self.offered(cx).get(at).map(Row::text) else { return false };
        self.address.typing = Some(Typing::Path);
        self.address.input.update(cx, |input, cx| {
            input.set_value(text, window, cx);
            input.focus(window, cx);
        });
        self.suggest(cx);
        true
    }

    pub(super) fn address_box(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = colors(cx);
        let sign = |name, _: &mut Context<Self>| icon(name, px(20.)).text_color(colors.muted).into_any_element();
        let (sign, name) = match (self.address.typing, self.current()) {
            (Some(Typing::Visited), _) => (sign("clock", cx), "window.address.visited"),
            (_, Some((_, Place::Folder(folder)))) => {
                (self.folder_sign(&folder, cx).into_any_element(), "window.address")
            }
            _ => (sign("folder", cx), "window.address"),
        };
        div()
            .debug_selector(|| "address".into())
            .flex_1()
            .h(px(touch::target(42.)))
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(14.))
            .rounded(px(11.))
            .border_2()
            .border_color(colors.accent)
            .capture_key_down(cx.listener(Self::address_key))
            .child(sign)
            .child(div().flex_1().child(
                Input::new(&self.address.input).aria_label(t(name)).appearance(false).text_size(letters(16., cx)),
            ))
            .child(div().text_size(letters(12.5, cx)).text_color(colors.muted).child(t("window.key.escape")))
            .into_any_element()
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/window/address_bar.rs"]
mod tests;
