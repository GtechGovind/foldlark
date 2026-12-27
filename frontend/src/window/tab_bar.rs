//! The title bar: the tabs, "new tab" and the window's own buttons.

use backend_core::{
    actions::ActionId,
    navigation::{Tab, TabId},
};
use gpui::{
    AccessibleAction, AnyElement, AppContext, Context, Div, ElementId, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Render, Role, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, WindowControlArea,
    div, prelude::FluentBuilder, px,
};
use gpui_component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};

use super::{
    MainWindow,
    words::{place_icon, place_name},
};
use crate::ui::{
    controls::{icon_button, pressable, with_shortcut},
    icons::{folder, icon},
    text::{t, t_with},
    theme::colors,
};

/// A tab on its way to another position or window.
pub struct DraggedTab(TabId);

/// Something dragged, shown at the pointer by its name.
pub struct DragLabel(pub SharedString);

impl Render for DragLabel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = colors(cx);
        div()
            .px(px(12.))
            .py(px(7.))
            .max_w(px(220.))
            .truncate()
            .rounded(px(7.))
            .bg(colors.raised)
            .border_1()
            .border_color(colors.line)
            .text_color(colors.text)
            .text_size(px(13.))
            .child(self.0.clone())
    }
}

impl MainWindow {
    pub(super) fn title_bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs: Vec<AnyElement> = (0..self.tabs.all().len()).filter_map(|at| self.tab(at, cx)).collect();
        div()
            .h(px(44.))
            .flex_none()
            .flex()
            .items_end()
            .gap(px(4.))
            .pl(px(10.))
            .bg(colors(cx).title_bar)
            .child(
                div()
                    .id("tabs")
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
            .child(
                icon_button("new-tab", "plus", with_shortcut(t("window.new_tab"), ActionId::NewTab))
                    .mb(px(5.))
                    .on_click(cx.listener(|this, _, window, cx| this.run_action(ActionId::NewTab, window, cx))),
            )
            // Not around the tabs, because Windows would then move the window instead of the tab.
            .child(div().flex_1().min_w(px(40.)).h_full().window_control_area(WindowControlArea::Drag))
            .child(
                window_button("minimize", "minimize", t("window.minimize"), WindowControlArea::Min, cx)
                    .on_a11y_action(AccessibleAction::Click, |_, window, _| window.minimize_window()),
            )
            .child(
                window_button(
                    "maximize",
                    "maximize",
                    t(if window.is_maximized() { "window.restore_size" } else { "window.maximize" }),
                    WindowControlArea::Max,
                    cx,
                )
                .on_a11y_action(AccessibleAction::Click, |_, window, _| window.zoom_window()),
            )
            .child(
                window_button("close-window", "close", t("window.close"), WindowControlArea::Close, cx)
                    .on_a11y_action(AccessibleAction::Click, |_, window, _| window.remove_window()),
            )
    }

    fn tab(&self, at: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tab = self.tabs.all().get(at)?;
        let (id, pinned) = (tab.id(), tab.is_pinned());
        let is_active = self.tabs.active().is_some_and(|active| active.id() == id);
        let colors = colors(cx);
        let place = &tab.panes.active().current().place;
        let name: SharedString = place_name(place, &self.sidebar.drives).into();
        let label = if pinned { t_with("window.tab.pinned", &name) } else { name.to_string() };
        let (this, drag_name) = (cx.weak_entity(), name.clone());
        let element = pressable(("tab", at), label, cx)
            .debug_selector(move || format!("tab-{at}"))
            .role(Role::Tab)
            .aria_selected(is_active)
            // Ctrl+Tab reaches the others.
            .tab_stop(is_active)
            .h(px(36.))
            .flex_none()
            .max_w(px(220.))
            .gap(px(8.))
            .pl(px(12.))
            .pr(px(if pinned { 12. } else { 4. }))
            .rounded_t(px(9.))
            .text_size(px(13.))
            .text_color(if is_active { colors.text } else { colors.muted })
            .when(is_active, |tab| tab.bg(colors.panel).font_weight(gpui::FontWeight(500.)))
            .when(!is_active, |tab| tab.hover(|tab| tab.bg(colors.raised)))
            .child(match place_icon(place) {
                Some(name) => icon(name, px(16.))
                    .text_color(if is_active { colors.text } else { colors.muted })
                    .into_any_element(),
                None => folder(px(16.), cx).into_any_element(),
            })
            .when(!pinned, |element| {
                element.child(div().min_w_0().truncate().child(name.clone())).child(self.close_button(tab, at, cx))
            })
            .on_click(cx.listener(move |this, _, window, cx| this.choose_tab(id, window, cx)))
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
        let this = cx.weak_entity();
        Some(
            element
                .context_menu(move |menu, _, _| {
                    let this = this.clone();
                    tab_menu(menu, pinned, move |action, window, cx| {
                        let _ = this.update(cx, |this, cx| {
                            this.choose_tab(id, window, cx);
                            this.run_action(action, window, cx);
                        });
                    })
                })
                .into_any_element(),
        )
    }

    fn close_button(&self, tab: &Tab, at: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let id = tab.id();
        icon_button(("close-tab", at), "close", with_shortcut(t("window.close_tab"), ActionId::CloseTab))
            .size(px(28.))
            .tab_stop(self.tabs.active().is_some_and(|active| active.id() == id))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.close_tab(id, window, cx);
            }))
    }
}

fn tab_menu(
    menu: PopupMenu,
    pinned: bool,
    run: impl Fn(ActionId, &mut Window, &mut gpui::App) + Clone + 'static,
) -> PopupMenu {
    let pin = if pinned { "window.tab.unpin" } else { "window.tab.pin" };
    let items = [
        ("window.tab.duplicate", ActionId::DuplicateTab),
        (pin, ActionId::PinTab),
        ("window.tab.to_window", ActionId::MoveTabToWindow),
        ("window.close_tab", ActionId::CloseTab),
    ];
    items.into_iter().fold(menu, |menu, (label, action)| {
        let run = run.clone();
        menu.item(PopupMenuItem::new(t(label)).on_click(move |_, window, cx| run(action, window, cx)))
    })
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
        .w(px(46.))
        .h_full()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .text_color(colors.text)
        .hover(move |style| style.bg(hover))
        .child(icon(name, px(14.)).text_color(colors.text))
}
