//! Typing a path. The box takes the place of the head, and offers the folders that fit.

pub(in crate::window) mod menu;

use backend_core::{
    items::ItemPath,
    navigation::{Place, Tool, typed_path},
};
use backend_engine::{
    Running,
    drives::{Found, Inside},
    places::Typed,
};
use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Role,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Task, Window, div, prelude::FluentBuilder, px,
};
use gpui_component::input::{Input, InputEvent, InputState};

use crate::window::{MainWindow, address_bar::menu::PlaceMenu, going::Step, words};
use crate::{
    app::Backend,
    ui::{
        icons::{folder, icon},
        text::t,
        theme::{colors, shadow},
    },
};

/// More than this and typing one more letter is faster than reading.
const MOST: usize = 8;

pub struct AddressBar {
    input: Entity<InputState>,
    is_typing: bool,
    /// Looks whether the typed path exists. Dropping it cancels the look.
    looking: Option<Task<()>>,
    suggestions: Suggestions,
    /// A path that was copied elsewhere. Gone with the first typed letter.
    copied: Option<ItemPath>,
    /// Looks at the clipboard once each time the box opens.
    copying: Option<Task<()>>,
    /// The folders beside a part, or those that a long line leaves out.
    pub places: Option<PlaceMenu>,
    _typed: Subscription,
}

/// The folders whose names go on like the typed one.
#[derive(Default)]
struct Suggestions {
    /// The folder they are in, so that it is read once.
    of: Option<ItemPath>,
    all: Vec<ItemPath>,
    chosen: Option<usize>,
    reading: Option<Task<()>>,
}

impl AddressBar {
    pub fn new(window: &mut Window, cx: &mut Context<MainWindow>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(t("window.address.example")));
        let typed = cx.subscribe_in(&input, window, |this, input, event, window, cx| match event {
            InputEvent::PressEnter { .. } => {
                let text = input.read(cx).value();
                match this.address.suggestions.chosen.and_then(|at| this.suggested(cx).into_iter().nth(at)) {
                    Some(folder) => this.go_to_typed(&folder.to_string_lossy(), window, cx),
                    None => this.go_to_typed(&text, window, cx),
                }
            }
            InputEvent::Change if this.address.is_typing => this.suggest(cx),
            _ => {}
        });
        Self {
            input,
            is_typing: false,
            looking: None,
            suggestions: Suggestions::default(),
            copied: None,
            copying: None,
            places: None,
            _typed: typed,
        }
    }

    pub fn is_typing(&self) -> bool {
        self.is_typing
    }

    /// Shows the name again.
    pub fn stop(&mut self) {
        (self.is_typing, self.looking, self.places) = (false, None, None);
        self.suggestions = Suggestions::default();
        (self.copied, self.copying) = (None, None);
    }
}

/// Looks at the clipboard. Tests never use the real one.
fn copied_path(cx: &Context<MainWindow>) -> Option<Running<ItemPath>> {
    if cfg!(test) { None } else { Backend::engine(cx).shell.copied_path().ok() }
}

/// The folder that is typed so far, and the beginning of the name after it.
fn typed_parts(text: &str) -> Option<(ItemPath, String)> {
    let (folder, name) = text.rsplit_once(['\\', '/'])?;
    Some((typed_path(&format!(r"{folder}\"))?, name.trim_end_matches('"').to_lowercase()))
}

/// A place by the name it has on screen. The desktop has no page, but Windows knows its folder.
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
        let place = self.active_panes().map(|panes| panes.active().current().place.clone());
        let path = match &place {
            Some(Place::Folder(folder)) => folder.to_string_lossy().into_owned(),
            _ => String::new(),
        };
        self.close_fan(cx);
        self.address.stop();
        self.address.is_typing = true;
        self.address.input.update(cx, |input, cx| {
            input.set_value(path, window, cx);
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        self.look_for_copied(cx);
        cx.notify();
    }

    /// Offers the path that was copied last, so that Enter goes there.
    fn look_for_copied(&mut self, cx: &mut Context<Self>) {
        let Some(look) = copied_path(cx) else { return };
        self.address.copying = Some(cx.spawn(async move |this, cx| {
            let Some(path) = look.next().await else { return };
            // The window may be closed by now.
            let _ = this.update(cx, |this, cx| this.offer_copied(path, cx));
        }));
    }

    fn offer_copied(&mut self, path: ItemPath, cx: &mut Context<Self>) {
        let is_here = matches!(self.current(), Some((_, Place::Folder(here))) if here == path);
        if self.address.is_typing && !is_here {
            self.address.copied = Some(path);
            self.address.suggestions.chosen = Some(0);
            cx.notify();
        }
    }

    fn go_to_typed(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = typed_path(text) else { return self.go_to_named(text, window, cx) };
        let Ok(look) = Backend::engine(cx).drives.look(vec![path]) else {
            return self.tell("window.busy", window, cx);
        };
        self.address.looking = Some(cx.spawn_in(window, async move |this, cx| {
            let Some((path, found)) = look.next().await else { return };
            // The window may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| {
                match found {
                    Found::Folder => this.go_to(Step::To(Place::Folder(path)), window, cx),
                    Found::File | Found::Packed => this.reveal(&path, window, cx),
                    // The text stays, so a small mistake can be corrected.
                    Found::Gone { .. } => return this.tell("window.address.missing", window, cx),
                }
                this.stop_typing(window, cx);
            });
        }));
    }

    /// For text that is no path: a place by its name on screen, or by one that Windows knows.
    fn go_to_named(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let is_desktop = text.trim().eq_ignore_ascii_case(t("window.desktop"));
        let text = if is_desktop { "shell:Desktop" } else { text };
        if let Some(place) = place_named(text) {
            self.go_to(Step::To(place), window, cx);
            return self.stop_typing(window, cx);
        }
        let text = text.trim().to_owned();
        // A name alone would be taken for a file in whatever folder the program last used.
        let is_name = text.starts_with("::{") || text.contains('%') || text.to_lowercase().starts_with("shell:");
        if !is_name {
            return self.tell("window.address.not_a_path", window, cx);
        }
        let Ok(find) = Backend::engine(cx).places.find(text.clone()) else {
            return self.tell("window.busy", window, cx);
        };
        self.address.looking = Some(cx.spawn_in(window, async move |this, cx| {
            let Some(found) = find.next().await else { return };
            // The window may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| {
                match found {
                    Typed::File(path) => this.reveal(&path, window, cx),
                    Typed::Here(place) => this.go_to(Step::To(place), window, cx),
                    Typed::Elsewhere => this.offer_explorer(text.into(), window, cx),
                    Typed::Nothing => return this.tell("window.address.missing", window, cx),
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

    /// Reads the folder that is typed, unless it is the one that was read last.
    fn suggest(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        (self.address.copied, self.address.copying) = (None, None);
        self.address.suggestions.chosen = None;
        let folder = typed_parts(&self.address.input.read(cx).value()).map(|(folder, _)| folder);
        if self.address.suggestions.of == folder {
            return;
        }
        self.address.suggestions = Suggestions { of: folder.clone(), ..Suggestions::default() };
        let engine = Backend::engine(cx);
        let show_hidden = engine.settings.read(|settings| settings.show_hidden);
        let Some(Ok(load)) = folder.map(|folder| engine.drives.folders_in(folder, show_hidden)) else { return };
        self.address.suggestions.reading = Some(cx.spawn(async move |this, cx| {
            // A path that is not there yet has nothing to offer.
            let Some(Ok(Inside { folders, .. })) = load.next().await else { return };
            // The window may be closed by now.
            let _ = this.update(cx, |this, cx| {
                this.address.suggestions.all = folders;
                cx.notify();
            });
        }));
    }

    fn suggested(&self, cx: &Context<Self>) -> Vec<ItemPath> {
        if let Some(copied) = &self.address.copied {
            return vec![copied.clone()];
        }
        let Some((_, start)) = typed_parts(&self.address.input.read(cx).value()) else { return Vec::new() };
        let fits = |folder: &&ItemPath| {
            folder.file_name().is_some_and(|name| {
                let name = name.to_string_lossy().to_lowercase();
                name.starts_with(&start) && name != start
            })
        };
        self.address.suggestions.all.iter().filter(fits).take(MOST).cloned().collect()
    }

    /// Escape ends it, the arrows choose, and Tab writes what is chosen.
    fn address_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.suggested(cx);
        let chosen = &mut self.address.suggestions.chosen;
        match event.keystroke.key.as_str() {
            "escape" => self.stop_typing(window, cx),
            "down" if !shown.is_empty() => *chosen = Some(chosen.map_or(0, |at| (at + 1) % shown.len())),
            "up" if !shown.is_empty() => {
                *chosen = Some(chosen.map_or(shown.len() - 1, |at| (at + shown.len() - 1) % shown.len()));
            }
            "tab" if !shown.is_empty() => {
                let folder = shown[chosen.unwrap_or(0)].clone();
                self.write_folder(&folder, window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn write_folder(&mut self, folder: &ItemPath, window: &mut Window, cx: &mut Context<Self>) {
        let text = format!(r"{}\", folder.to_string_lossy().trim_end_matches('\\'));
        self.address.input.update(cx, |input, cx| {
            input.set_value(text, window, cx);
            input.focus(window, cx);
        });
        self.suggest(cx);
    }

    pub(super) fn address_box(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = colors(cx);
        div()
            .debug_selector(|| "address".into())
            .flex_1()
            .h(px(42.))
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(14.))
            .rounded(px(11.))
            .border_2()
            .border_color(colors.accent)
            .capture_key_down(cx.listener(Self::address_key))
            .child(icon("folder", px(20.)).text_color(colors.muted))
            .child(div().flex_1().child(
                Input::new(&self.address.input).aria_label(t("window.address")).appearance(false).text_size(px(16.)),
            ))
            .child(div().text_size(px(12.5)).text_color(colors.muted).child(t("window.key.escape")))
            .into_any_element()
    }

    /// Below the box, over the files.
    pub(super) fn suggestions(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let shown = if self.address.is_typing { self.suggested(cx) } else { Vec::new() };
        if shown.is_empty() {
            return None;
        }
        let colors = colors(cx);
        let rows = shown.into_iter().enumerate().map(|(at, own)| {
            let is_chosen = self.address.suggestions.chosen == Some(at);
            let is_copied = self.address.copied.is_some();
            let name = match is_copied {
                true => SharedString::from(own.display().to_string()),
                false => words::folder_name(&own, &self.sidebar.drives).into(),
            };
            div()
                .id(("suggestion", at))
                .debug_selector(move || format!("suggestion-{at}"))
                .role(Role::ListBoxOption)
                .aria_label(name.clone())
                .aria_selected(is_chosen)
                .h(px(36.))
                .flex()
                .items_center()
                .gap(px(13.))
                .px(px(12.))
                .rounded(px(10.))
                .font_weight(gpui::FontWeight(500.))
                .map(|row| if is_chosen { row.bg(colors.selected) } else { row.hover(|row| row.bg(colors.raised)) })
                .child(if is_copied {
                    icon("paste", px(20.)).text_color(colors.muted).into_any_element()
                } else {
                    folder(px(20.), cx).into_any_element()
                })
                .child(div().flex_1().min_w_0().truncate().text_ellipsis_middle().child(name))
                .when(is_copied, |row| {
                    row.child(div().flex_none().text_color(colors.muted).child(t("window.address.copied")))
                })
                // Before the click outside the box ends the typing.
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.go_to_typed(&own.to_string_lossy(), window, cx);
                    }),
                )
        });
        Some(
            div()
                .id("suggestions")
                .role(Role::ListBox)
                .aria_label(t("window.address.suggestions"))
                .occlude()
                .absolute()
                .left(px(14.))
                .top(px(58.))
                .w(px(520.))
                .max_w_full()
                .p(px(8.))
                .rounded(px(16.))
                .bg(colors.panel)
                .shadow(shadow(true, cx))
                .children(rows)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/window/address_bar.rs"]
mod tests;
