//! The title bar: the tabs, "new tab" and the window's own buttons.

use std::rc::Rc;

use backend_core::{
    actions::ActionId,
    navigation::{Tab, TabId},
};
use gpui::{
    AccessibleAction, AnyElement, App, AppContext, Context, Div, ElementId, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Render, Rgba, Role, SharedString, Stateful, StatefulInteractiveElement, Styled, Window,
    WindowControlArea, div, linear_color_stop, linear_gradient, prelude::FluentBuilder, px,
};
use gpui_component::{Disableable, ElementExt, Sizable};

use crate::ui::{
    controls::{icon_button, pressable, quiet, with_shortcut},
    icons::{folder, icon},
    keys,
    text::{t, t_with},
    theme::{colors, letters, sizes, small_shadow},
    touch,
};
use crate::window::{
    MainWindow,
    sidebar::rows::name_and_end,
    spring::{Spot, springs},
    stack::{Layout, TOP},
    words::place_icon,
};
use crate::{app::Backend, menus};

/// A tab on its way to another position or window.
pub struct DraggedTab(TabId);

/// Something dragged, shown at the pointer by its name.
pub struct DragLabel(pub SharedString);

impl Render for DragLabel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = colors(cx);
        div()
            .px(px(14.))
            .py(px(9.))
            .max_w(px(260.))
            .truncate()
            .rounded(px(13.))
            .bg(colors.panel)
            .shadow(small_shadow(cx))
            .text_color(colors.text)
            .font_weight(gpui::FontWeight(640.))
            .child(self.0.clone())
    }
}

impl MainWindow {
    pub(in crate::window) fn title_bar(
        &self,
        layout: &Layout,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let is_small = layout.is_small;
        let all = self.tabs.all();
        let tabs: Vec<AnyElement> = (0..all.len()).filter_map(|at| self.tab(at, cx)).collect();
        let active = self.tabs.active().and_then(|active| all.iter().position(|tab| tab.id() == active.id()));
        let (strip, room) = (self.tab_strip.clone(), self.tab_room.clone());
        // What is not in sight at the left and at the right.
        let hidden = [-strip.offset().x, strip.max_offset().x + strip.offset().x].map(|hidden| hidden > px(1.));
        // Grey when there is nothing to go to.
        let button = |name, label, action: ActionId, cx: &mut Context<Self>| {
            let is_off = action.action().blocked_by(&self.situation(false, cx)).is_some();
            icon_button(name, name, with_shortcut(t(label), action, cx))
                .disabled(is_off)
                .on_click(cx.listener(move |this, _, window, cx| this.run_action(action, window, cx)))
        };
        let (back, forward) = (self.step_button(false, cx), self.step_button(true, cx));
        let new_tab = button("plus", "window.new_tab", ActionId::NewTab, cx).size(px(34.));
        let maximize = if window.is_maximized() { "window.restore_size" } else { "window.maximize" };
        let width = px(touch::target(if is_small { 40. } else { 44. }));
        div()
            .h(px(TOP))
            .flex_none()
            .flex()
            .items_center()
            .child(
                div()
                    // The icon of the first tab stands above the edge of the sheets.
                    .when(!is_small, |start| start.w(px(12. + sizes(cx).sidebar)).pl(px(12.)))
                    .when(is_small, |start| start.pl(px(10.)).pr(px(4.)))
                    .h_full()
                    .flex_none()
                    .flex()
                    .items_center()
                    .child(back)
                    .when(!is_small, |start| start.child(forward).child(drag_area())),
            )
            .child(
                div()
                    .relative()
                    .min_w_0()
                    .flex()
                    .on_prepaint(move |bounds, window, _| {
                        let (new, old) = ((bounds.size.width, strip.max_offset().x), room.get());
                        if new == old {
                            return;
                        }
                        room.set(new);
                        if new.0 != old.0
                            && let Some(active) = active
                        {
                            strip.scroll_to_item(active);
                        }
                        window.on_next_frame(|window, _| window.refresh());
                    })
                    .child(
                        div()
                            .id("tabs")
                            .debug_selector(|| "tabs".into())
                            .role(Role::TabList)
                            .aria_label(t("window.tabs"))
                            .min_w_0()
                            .flex()
                            .gap(px(4.))
                            .overflow_x_scroll()
                            .track_scroll(&self.tab_strip)
                            .on_mouse_up_out(
                                MouseButton::Left,
                                cx.listener(|this, event: &gpui::MouseUpEvent, window, cx| {
                                    this.tab_dropped_outside(event.position, window, cx);
                                }),
                            )
                            .children(tabs),
                    )
                    .when(hidden[0], |strip| strip.child(more_tabs(true, cx)))
                    .when(hidden[1], |strip| strip.child(more_tabs(false, cx))),
            )
            .child(div().ml(px(4.)).flex_none().child(new_tab))
            .children(self.workspace_name(cx).filter(|_| !is_small))
            .children(Backend::engine(cx).is_private.then(|| private_mark(is_small, cx)))
            .child(drag_area().min_w(px(24.)))
            .child(if is_small {
                stay_in_pane(button("search", "window.find", ActionId::ShowCommands, cx)).into_any_element()
            } else {
                stay_in_pane(search_box(cx)).into_any_element()
            })
            .child(div().w(px(6.)).flex_none())
            .child(
                window_button("minimize", "minimize", t("window.minimize"), WindowControlArea::Min, cx)
                    .w(width)
                    .on_a11y_action(AccessibleAction::Click, |_, window, _| window.minimize_window()),
            )
            .child(
                window_button("maximize", "maximize", t(maximize), WindowControlArea::Max, cx)
                    .w(width)
                    .on_a11y_action(AccessibleAction::Click, |_, window, _| window.zoom_window()),
            )
            .child(
                window_button("close-window", "close", t("window.close"), WindowControlArea::Close, cx)
                    .w(width)
                    .on_a11y_action(AccessibleAction::Click, |_, window, _| window.remove_window()),
            )
    }

    fn tab(&self, at: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tab = self.tabs.all().get(at)?;
        let (id, pinned) = (tab.id(), tab.is_pinned());
        let is_active = self.tabs.active().is_some_and(|active| active.id() == id);
        let colors = colors(cx);
        let place = &tab.panes.active().current().place;
        let name: SharedString = self.place_name(place, cx).into();
        let label = if pinned { t_with("window.tab.pinned", &name) } else { name.to_string() };
        let (strip, width) = (self.tab_strip.clone(), self.tab_width.clone());
        let (this, drag_name) = (cx.weak_entity(), name.clone());
        let element = pressable(("tab", at), label, cx)
            .debug_selector(move || format!("tab-{at}"))
            .role(Role::Tab)
            .aria_selected(is_active)
            // Ctrl+Tab reaches the others.
            .tab_stop(is_active)
            .h(px(34.))
            .flex_none()
            .max_w(letters(220., cx))
            .gap(px(8.))
            .px(px(12.))
            .rounded(px(10.))
            .text_color(if is_active { colors.text } else { colors.muted })
            .when(is_active, |tab| {
                tab.bg(colors.panel).on_prepaint(move |bounds, window, _| {
                    // With a longer name it would be cut at the edge of the strip.
                    if width.replace(bounds.size.width) != bounds.size.width {
                        strip.scroll_to_item(at);
                        window.on_next_frame(|window, _| window.refresh());
                    }
                })
            })
            .font_weight(gpui::FontWeight(if is_active { 620. } else { 480. }))
            .when(!is_active, |tab| tab.hover(|tab| tab.bg(colors.raised)))
            .child(match place_icon(place) {
                Some(name) => icon(name, px(17.))
                    .text_color(if is_active { colors.text } else { colors.muted })
                    .into_any_element(),
                None => folder(px(19.), cx).into_any_element(),
            })
            .when(!pinned, |element| element.child(div().min_w_0().truncate().child(name.clone())))
            // Only the active one, so that a click to choose a tab never closes it.
            .when(!pinned && is_active, |element| element.child(self.close_button(tab, at, cx)))
            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                let closes = Backend::engine(cx).settings.read(|settings| settings.double_click_closes_tab);
                if closes && !pinned && event.click_count() == 2 {
                    this.close_tab(id, window, cx);
                } else {
                    this.choose_tab(id, window, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                    let view = cx.weak_entity();
                    let heard = Rc::new(move |action, window: &mut Window, cx: &mut App| {
                        // The window may be closing.
                        let _ = view.update(cx, |this, cx| {
                            this.choose_tab(id, window, cx);
                            this.run_action(action, window, cx);
                        });
                    });
                    menus::open(
                        menus::tab_menu(pinned, &this.situation(false, cx), heard),
                        event.position,
                        this.run.clone(),
                        window,
                        cx,
                    );
                }),
            )
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(move |this, _, window, cx| {
                    if !pinned {
                        this.close_tab(id, window, cx);
                    }
                }),
            )
            .on_drag(DraggedTab(id), move |_, _, _, cx| {
                // The window may be closing. Then the drag ends with it.
                let _ = this.update(cx, |this, _| this.dragged = Some(id));
                cx.new(|_| DragLabel(drag_name.clone()))
            })
            .drag_over::<DraggedTab>(move |style, _, _, _| style.bg(colors.raised).border_color(colors.accent))
            .on_drop(cx.listener(move |this, dragged: &DraggedTab, _, cx| {
                this.dragged = None;
                this.tabs.move_to(dragged.0, at);
                cx.notify();
            }));
        Some(springs(element, Spot::Tab(id), cx).into_any_element())
    }

    fn close_button(&self, tab: &Tab, at: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let id = tab.id();
        icon_button(("close-tab", at), "close", with_shortcut(t("window.close_tab"), ActionId::CloseTab, cx))
            .with_size(px(20.))
            .size(px(22.))
            .mr(px(-4.))
            .rounded(px(7.))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.close_tab(id, window, cx);
            }))
    }
}

/// An empty part, by which the window is moved. Never around a tab, because Windows would then
/// move the window instead of the tab.
fn drag_area() -> Div {
    div().flex_1().h_full().window_control_area(WindowControlArea::Drag)
}

/// At an end of the strip, where it goes on.
fn more_tabs(is_left: bool, cx: &App) -> impl IntoElement + use<> {
    let frame = Rgba { a: 1., ..colors(cx).frame };
    let turn = if is_left { 270. } else { 90. };
    let fade = linear_gradient(turn, linear_color_stop(frame.opacity(0.), 0.), linear_color_stop(frame, 1.));
    div()
        .debug_selector(move || if is_left { "tabs-left" } else { "tabs-right" }.into())
        .absolute()
        .top_0()
        .h_full()
        .w(px(32.))
        .bg(fade)
        .map(|fade| if is_left { fade.left_0() } else { fade.right_0() })
}

/// A click leaves the keyboard where it is, so that a command from the search reaches the files.
fn stay_in_pane<E: InteractiveElement>(element: E) -> E {
    element.on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
}

/// Looks like a box to type in, and opens the search.
fn search_box(cx: &mut Context<MainWindow>) -> Stateful<Div> {
    let muted = colors(cx).muted;
    pressable("search", with_shortcut(t("window.find"), ActionId::ShowCommands, cx), cx)
        .debug_selector(|| "search".into())
        .w(px(300.))
        // It gives its room away before a tab is out of sight.
        .flex_shrink(1000.)
        .min_w(px(140.))
        .h(px(36.))
        .gap(px(10.))
        .px(px(12.))
        .rounded(px(11.))
        .bg(quiet(cx))
        .text_color(muted)
        .cursor_text()
        .child(icon("search", px(18.)).text_color(muted))
        .child(name_and_end(
            t("window.find").into(),
            div().text_size(letters(12., cx)).children(keys::text_of(ActionId::ShowCommands, cx)),
            cx,
        ))
        .on_click(cx.listener(|this, _, window, cx| this.run_action(ActionId::ShowCommands, window, cx)))
}

/// Windows itself does what these say, because of the area. That also gives the snap layouts on Maximize.
/// Only a screen reader needs an action of its own.
fn window_button(
    id: impl Into<ElementId>,
    name: &'static str,
    label: &'static str,
    area: WindowControlArea,
    cx: &Context<MainWindow>,
) -> Stateful<Div> {
    let colors = colors(cx);
    let hover = if area == WindowControlArea::Close { colors.danger } else { colors.raised };
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .window_control_area(area)
        .h(px(52.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .text_color(colors.text)
        .hover(move |style| style.bg(hover))
        .child(icon(name, px(if name == "maximize" { 16. } else { 18. })).text_color(colors.text))
}
/// Says that this window remembers nothing.
fn private_mark(is_small: bool, cx: &App) -> impl IntoElement + use<> {
    div()
        .id("private")
        .debug_selector(|| "private".into())
        .role(Role::Status)
        .aria_label(t("window.private"))
        .ml(px(10.))
        .h(px(26.))
        .px(px(10.))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded(px(13.))
        .bg(colors(cx).raised)
        .child(icon("lock", px(15.)))
        .when(!is_small, |mark| mark.child(t("window.private")))
}
