//! The panes of the tab in front, beside and below each other.

use backend_core::navigation::{Place, Side};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Pixels, Role, StatefulInteractiveElement,
    Styled, Window, div, prelude::FluentBuilder, px,
};
use gpui_component::{Sizable, tooltip::Tooltip};

use super::{MainWindow, going::Step, words::place_icon};
use crate::ui::{
    controls::icon_button,
    icons::{folder, icon},
    motion,
    text::t,
    theme::colors,
    touch,
};

/// Around the panes and between them.
const GAP: Pixels = px(12.);

impl MainWindow {
    /// Below a head, which has space of its own, or at the top of the sheet.
    pub(super) fn panes(&self, is_below_head: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let sides: Vec<Side> = self.active_panes().map(|panes| panes.sides().collect()).unwrap_or_default();
        let split = sides.len() > 1;
        let mut column = |top: Side, below: Side| {
            let there = [top, below].into_iter().filter(|side| sides.contains(side));
            let panes: Vec<AnyElement> = there.filter_map(|side| self.pane(side, split, cx)).collect();
            let column = div().flex_1().min_w_0().min_h_0().flex().flex_col().gap(GAP).children(panes);
            sides.contains(&top).then_some(column)
        };
        let columns = [column(Side::Left, Side::LowerLeft), column(Side::Right, Side::LowerRight)];
        div()
            .id("panes")
            .role(Role::Main)
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .when(split, |panes| panes.gap(GAP).px(GAP).pb(GAP))
            .when(split && !is_below_head, |panes| panes.pt(GAP))
            .children(columns.into_iter().flatten())
    }

    fn pane(&self, side: Side, split: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tab = self.tabs.active()?;
        let pane = self.panes.get(&(tab.id(), side))?;
        let is_active = tab.panes.active_side() == side;
        let label = match (side, is_active && split) {
            (Side::Left, false) => "window.pane.left",
            (Side::Left, true) => "window.pane.left_active",
            (Side::LowerLeft, false) => "window.pane.lower_left",
            (Side::LowerLeft, true) => "window.pane.lower_left_active",
            (Side::Right, false) => "window.pane.right",
            (Side::Right, true) => "window.pane.right_active",
            (Side::LowerRight, false) => "window.pane.lower_right",
            (Side::LowerRight, true) => "window.pane.lower_right_active",
        };
        let activate = cx.listener(move |this, _: &gpui::MouseDownEvent, window, cx| {
            this.activate_side(side, window, cx);
        });
        let content = div().flex_1().min_h_0().overflow_hidden().map(|content| match pane.shown_folder() {
            Some(folder) => content.child(folder.clone()),
            None if pane.shown_tool().is_some() => {
                content.children(pane.shown_tool().map(|tool| tool.draw(!split, cx)))
            }
            None if pane.place == Place::Settings => content.children(pane.settings.clone().inspect(|settings| {
                settings.update(cx, |settings, _| settings.is_alone = !split);
            })),
            None => content.children(pane.home.clone()),
        });
        let element = div()
            .id(("pane", side as usize))
            .debug_selector(move || format!("pane-{side:?}"))
            .role(Role::Group)
            .aria_label(t(label))
            .track_focus(&pane.focus)
            .capture_any_mouse_down(activate)
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .when(split, |element| element.child(self.pane_title(side, is_active, cx)))
            .child(if pane.shown > 1 {
                motion::replace(content, ("shown", pane.shown), pane.is_deeper, cx).into_any_element()
            } else {
                // A new window or tab shows its folder at once. There is nothing it could replace.
                content.into_any_element()
            });
        Some(element.into_any_element())
    }

    /// Takes a pane away. The page of a tool only makes room for what was there before it.
    fn close_pane(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let is_tool = |place: &Place| matches!(place, Place::Tool(_));
        let history = self.active_panes().and_then(|panes| panes.side(side)).filter(|it| is_tool(&it.current().place));
        let before = history.and_then(|it| it.places(false, usize::MAX).iter().position(|place| !is_tool(place)));
        let Some(at) = before else { return self.change_grid(|panes| panes.close(side), window, cx) };
        self.activate_side(side, window, cx);
        self.go_to(Step::Jump { forward: false, steps: at + 1 }, window, cx);
    }

    /// Which folder a side shows, and which one is active.
    fn pane_title(&self, side: Side, is_active: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let place = self.tabs.active().and_then(|tab| tab.panes.side(side)).map(|history| &history.current().place);
        let name = place.map(|place| self.place_name(place, cx)).unwrap_or_default();
        let sign = place.and_then(place_icon);
        let above = match place {
            Some(Place::Folder(path)) => path.parent().map(|above| above.to_string_lossy().into_owned()),
            _ => None,
        };
        let is_tool = matches!(place, Some(Place::Tool(_)));
        let closes = t(if is_tool { "window.back" } else { "window.pane.close" });
        // With two panes it is plain which one the other is.
        let panes = self.active_panes().filter(|panes| panes.count() > 2);
        let is_target = panes.is_some_and(|panes| panes.other_side() == side);
        div()
            .h(px(touch::target(40.)))
            .mb(px(4.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .pl(px(14.))
            .pr(px(5.))
            .rounded(px(11.))
            .bg(if is_active { colors.selected } else { colors.behind[1] })
            .child(match sign {
                Some(sign) => icon(sign, px(20.)).into_any_element(),
                None => folder(px(20.), cx).into_any_element(),
            })
            .child(
                div()
                    .flex_none()
                    .max_w(gpui::relative(0.6))
                    .truncate()
                    .font_weight(gpui::FontWeight(if is_active { 660. } else { 520. }))
                    .child(name),
            )
            .child(div().flex_1().min_w_0().truncate().text_ellipsis_start().text_color(colors.muted).children(above))
            .children(is_target.then(|| {
                div()
                    .id(("target-pane", side as usize))
                    .role(Role::Image)
                    .aria_label(t("window.pane.target"))
                    .tooltip(|window, cx| Tooltip::new(t("window.pane.target")).build(window, cx))
                    .flex_none()
                    .child(icon("copy", px(18.)).text_color(colors.muted))
            }))
            .child(
                icon_button(("close-pane", side as usize), "close", closes)
                    .debug_selector(move || format!("close-{side:?}"))
                    .with_size(px(20.))
                    .size(px(30.))
                    .on_click(cx.listener(move |this, _, window, cx| this.close_pane(side, window, cx))),
            )
    }
}
