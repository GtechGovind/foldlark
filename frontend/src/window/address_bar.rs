//! Back, forward and up, the address with its parts, the search button and the view buttons.

use backend_core::{
    actions::ActionId,
    navigation::{Place, address_parts, typed_path},
};
use backend_engine::drives::Found;
use gpui::{
    AnyElement, AppContext, Context, Div, Entity, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    ScrollHandle, StatefulInteractiveElement, Styled, Subscription, Task, Window, div, prelude::FluentBuilder, px,
};
use gpui_component::{
    Disableable, Selectable,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
};

use super::{MainWindow, going::Step, pane::Pane, place_menu::PlaceMenu, words};
use crate::{
    app::Backend,
    ui::{
        controls::{icon_button, pressable, with_shortcut},
        icons::icon,
        text::t,
        theme::{self, colors},
    },
};

pub struct AddressBar {
    input: Entity<InputState>,
    is_typing: bool,
    /// Looks whether the typed path exists. Dropping it cancels the look.
    looking: Option<Task<()>>,
    /// The folders beside a part.
    pub beside: Option<PlaceMenu>,
    scroll: ScrollHandle,
    _typed: Subscription,
}

impl AddressBar {
    pub fn new(window: &mut Window, cx: &mut Context<MainWindow>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(t("window.address.example")));
        let typed = cx.subscribe_in(&input, window, |this, input, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                let text = input.read(cx).value();
                this.go_to_typed(&text, window, cx);
            }
        });
        Self { input, is_typing: false, looking: None, beside: None, scroll: ScrollHandle::new(), _typed: typed }
    }

    /// Shows the parts again.
    pub fn stop(&mut self) {
        (self.is_typing, self.looking, self.beside) = (false, None, None);
    }

    pub fn menu(&self) -> Option<AnyElement> {
        self.beside.as_ref().and_then(PlaceMenu::element)
    }
}

impl MainWindow {
    /// The end of a long path matters most.
    pub(super) fn show_address_end(&self) {
        if let Some(Place::Folder(folder)) = self.active_panes().map(|panes| &panes.active().current().place) {
            self.address.scroll.scroll_to_item(address_parts(folder).len().saturating_sub(1));
        }
    }

    /// Turns the address into a text box.
    pub(super) fn edit_address(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = match self.active_panes().map(|panes| &panes.active().current().place) {
            Some(Place::Folder(folder)) => folder.to_string_lossy().into_owned(),
            _ => String::new(),
        };
        self.address.stop();
        self.address.is_typing = true;
        self.address.input.update(cx, |input, cx| {
            input.set_value(path, window, cx);
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        cx.notify();
    }

    fn go_to_typed(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = typed_path(text) else { return self.tell("window.address.not_a_path", window, cx) };
        let Ok(look) = Backend::engine(cx).drives.look(vec![path]) else {
            return self.tell("window.busy", window, cx);
        };
        self.address.looking = Some(cx.spawn_in(window, async move |this, cx| {
            let Some((path, found)) = look.next().await else { return };
            // The window may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| {
                match found {
                    Found::Folder => this.go_to(Step::To(Place::Folder(path)), window, cx),
                    Found::File => this.reveal(&path, window, cx),
                    // The text stays, so a small mistake can be corrected.
                    Found::Gone { .. } => return this.tell("window.address.missing", window, cx),
                }
                this.stop_typing(window, cx);
            });
        }));
    }

    pub(super) fn stop_typing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.address.stop();
        self.focus_pane(window, cx);
        cx.notify();
    }

    pub(super) fn address_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = colors(cx);
        let in_folder = self.active_panes().is_some_and(|panes| panes.active().current().place != Place::Home);
        let is_split = self.active_panes().is_some_and(|panes| panes.is_split());
        div()
            .h(px(54.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(12.))
            .bg(colors.panel)
            .border_b_1()
            .border_color(colors.line)
            .child(self.action_button("back", "window.back", ActionId::GoBack, cx))
            .child(self.action_button("forward", "window.forward", ActionId::GoForward, cx))
            .child(self.action_button("up", "window.up", ActionId::GoUp, cx))
            .child(if self.address.is_typing { self.text_box(cx) } else { self.parts(cx) })
            .child(self.search_button(cx))
            .when(in_folder, |bar| {
                let icons = self.active_pane().and_then(Pane::shown_folder).map(|folder| folder.read(cx).view().icons);
                let list = self.action_button("list", "window.view_details", ActionId::ViewDetails, cx);
                let grid = self.action_button("grid", "window.view_icons", ActionId::ViewIcons, cx);
                bar.child(list.selected(icons == Some(false))).child(grid.selected(icons == Some(true)))
            })
            .child(
                self.action_button("split", "window.split", ActionId::SplitPanes, cx)
                    .selected(is_split)
                    .toggled(is_split),
            )
    }

    /// A button for one action. When it cannot run now, it is grey and says why.
    pub(super) fn action_button(
        &self,
        icon: &'static str,
        label: &'static str,
        action: ActionId,
        cx: &mut Context<Self>,
    ) -> Button {
        let blocked = action.action().blocked_by(&self.situation(action == ActionId::Paste, cx));
        let tooltip = match blocked {
            Some(needs) => t(words::blocked(needs)).to_string(),
            None => with_shortcut(t(label), action),
        };
        icon_button(icon, icon, t(label))
            .tooltip(tooltip)
            .disabled(blocked.is_some())
            .on_click(cx.listener(move |this, _, window, cx| this.run_action(action, window, cx)))
    }

    fn text_box(&self, cx: &mut Context<Self>) -> AnyElement {
        address_box()
            // Escape puts the parts back.
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.stop_typing(window, cx);
                }
            }))
            .child(Input::new(&self.address.input).aria_label(t("window.address")).h(px(36.)))
            .into_any_element()
    }

    fn parts(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = colors(cx);
        let mut parts: Vec<AnyElement> = Vec::new();
        match self.active_panes().map(|panes| &panes.active().current().place) {
            Some(Place::Folder(folder)) => {
                let all = address_parts(folder);
                let last = all.len().saturating_sub(1);
                for (at, part) in all.into_iter().enumerate() {
                    let name = words::folder_name(&part.folder, &self.sidebar.drives);
                    // A share on a network has no list of others beside it.
                    let has_beside = part.folder.parent().is_some() || !name.starts_with('\\');
                    let beside = has_beside.then(|| self.beside_button(at, &name, part.folder.clone(), cx));
                    let part = part_button(at, name, at == last, Place::Folder(part.folder), cx);
                    parts.push(
                        div()
                            .debug_selector(
                                move || if at == last { "address-end".into() } else { format!("address-{at}") },
                            )
                            .flex_none()
                            .flex()
                            .children(beside)
                            .child(part)
                            .into_any_element(),
                    );
                }
            }
            Some(place) => {
                let name = words::place_name(place, &self.sidebar.drives);
                parts.push(part_button(0, name, true, place.clone(), cx).into_any_element());
            }
            None => {}
        }
        address_box()
            .h(px(36.))
            .flex()
            .items_center()
            .pl(px(4.))
            .rounded(px(8.))
            .bg(colors.background)
            .border_1()
            .border_color(colors.line)
            .text_size(px(13.5))
            .child(
                div()
                    .id("address-parts")
                    .min_w_0()
                    .flex()
                    .items_center()
                    .overflow_x_scroll()
                    .track_scroll(&self.address.scroll)
                    .children(parts),
            )
            .child(
                pressable("type-address", with_shortcut(t("window.address.type"), ActionId::EditAddress), cx)
                    .flex_1()
                    .min_w(px(28.))
                    .h_full()
                    .rounded(px(7.))
                    .cursor_text()
                    .on_click(cx.listener(|this, _, window, cx| this.edit_address(window, cx))),
            )
            .into_any_element()
    }

    fn search_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = colors(cx);
        let shortcut = ActionId::ShowCommands.action().shortcut.as_ref().map(crate::ui::text::shortcut);
        pressable("search", t("window.search"), cx)
            .flex_shrink_1()
            .w(px(320.))
            .min_w(px(36.))
            .overflow_hidden()
            .h(px(36.))
            .gap(px(9.))
            .px(px(10.))
            .rounded(px(8.))
            .border_color(colors.line)
            .text_size(px(13.5))
            .text_color(colors.muted)
            .cursor_pointer()
            .hover(|button| button.bg(colors.raised))
            .child(icon("search", px(16.)).text_color(colors.muted))
            .child(div().flex_1().min_w_0().truncate().child(t("window.search")))
            .children(shortcut.map(|shortcut| {
                div()
                    .flex_none()
                    .px(px(6.))
                    .rounded(px(5.))
                    .border_1()
                    .border_color(colors.line)
                    .font_family(theme::MONO)
                    .text_size(px(12.))
                    .child(shortcut)
            }))
            .on_click(cx.listener(|this, _, window, cx| this.show_palette(window, cx)))
    }
}

/// In a small window the address and the search button shrink together, so neither is squeezed out.
fn address_box() -> Div {
    div().debug_selector(|| "address".into()).flex_basis(px(320.)).flex_grow_1().flex_shrink_1().min_w_0()
}

/// One part of the path. Pressing it opens that folder.
fn part_button(at: usize, name: String, is_last: bool, place: Place, cx: &mut Context<MainWindow>) -> Button {
    let colors = colors(cx);
    Button::new(("part", at))
        .ghost()
        .h(px(28.))
        .px(px(8.))
        .flex_none()
        .max_w(px(260.))
        .text_size(px(13.5))
        .text_color(if is_last { colors.text } else { colors.muted })
        .when(is_last, |button| button.font_weight(gpui::FontWeight(600.)))
        .label(name)
        .on_click(cx.listener(move |this, _, window, cx| {
            this.go_to(Step::To(place.clone()), window, cx);
            this.focus_pane(window, cx);
        }))
}
