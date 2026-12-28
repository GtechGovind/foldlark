//! Draws the sheets: the lines behind, their folders when they are slid apart, and the open one in front.

use backend_core::{items::ItemPath, navigation::Place};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, StatefulInteractiveElement, Styled,
    Window, div, prelude::FluentBuilder, px,
};

use super::{
    MainWindow,
    going::Step,
    spring::{Spot, covers, springs},
    stack::{INSET, Layout, TOP, left_out, strip},
    words,
};
use crate::ui::{
    controls::pressable,
    icons::{folder, icon},
    text::{number, t, t_with},
    theme::{colors, letters, shadow, sizes},
    touch,
};

impl MainWindow {
    /// What lies on the front sheet: the head, the panes and the details beside them.
    pub(super) fn front(&self, width: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if let Some(tool) = self.cover() {
            return tool.draw();
        }
        let head = self.head(width, cx);
        let panes = self.panes(head.is_some(), cx);
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .children(head)
            .child(div().flex_1().min_h_0().flex().child(panes).children(self.details_panel(window, cx)))
            .children(self.terminal_panel(window, cx))
            .children(self.touch_bar(cx))
            .children(self.suggestions(cx))
            .into_any_element()
    }

    /// Everything beside the sidebar: the sheets behind, and `front` on the sheet before them.
    pub(super) fn stack(
        &mut self,
        layout: &Layout,
        front: AnyElement,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let lines = self.lines_behind(layout.is_small);
        let (open, moved) = (self.fan.open.draw(window, cx), self.swiped.draw(window, cx));
        let tops = self.tops(&lines, layout.sheets.size.height.into(), cx);
        let colors = colors(cx);
        let top = tops.last().copied().unwrap_or_default();
        let corners = px(sizes(cx).corners);
        let place = self.active_panes().and_then(|panes| panes.active().beside(moved < 0.));
        let under = place.filter(|_| moved != 0.).map(|place| {
            // The place that comes when the fingers go on.
            div()
                .absolute()
                .top(px(top))
                .left_0()
                .right_0()
                .bottom_0()
                .rounded(corners)
                .bg(colors.behind[1])
                .px(px(24.))
                .pt(px(19.))
                .when(moved < 0., |under| under.flex().justify_end())
                .text_size(letters(24., cx))
                .font_weight(gpui::FontWeight(680.))
                .text_color(colors.muted)
                .child(self.place_name(place, cx))
        });
        let sheets: Vec<AnyElement> = (0..lines.len())
            .map(|at| {
                let height = tops[at + 1] - tops[at];
                self.sheet_behind(at, &lines, (tops[at], height), open, layout, cx)
            })
            .collect();
        div()
            .absolute()
            .left(layout.sheets.origin.x)
            .top(layout.sheets.origin.y - px(TOP))
            .w(layout.sheets.size.width)
            .h(layout.sheets.size.height)
            // Going forward, the sheet must not slide over the sidebar.
            .when(moved < 0., |stack| stack.overflow_hidden())
            .children(sheets)
            .children(under)
            .child(
                div()
                    .id("front")
                    .debug_selector(|| "front".into())
                    .occlude()
                    .absolute()
                    .top(px(top))
                    .bottom_0()
                    .left(px(moved))
                    .right(px(-moved))
                    .rounded(corners)
                    .overflow_hidden()
                    .bg(colors.panel)
                    .shadow(shadow(false, cx))
                    .flex()
                    .flex_col()
                    // With the sheets apart, a click here means: back to my files.
                    .when(open > 0., |front| {
                        front.capture_any_mouse_down(cx.listener(|this, _, _, cx| this.close_fan(cx)))
                    })
                    .map(|front| covers(front, cx))
                    .child(front),
            )
            .into_any_element()
    }

    /// One sheet behind, `height` of which is free of the next one.
    fn sheet_behind(
        &self,
        at: usize,
        lines: &[Vec<ItemPath>],
        (top, height): (f32, f32),
        open: f32,
        layout: &Layout,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = colors(cx);
        let inset = px(INSET * (lines.len() - at) as f32);
        let line = &lines[at];
        let nearest = line.last().cloned();
        let room = f32::from(layout.sheets.size.width) - 2. * f32::from(inset) - 40.;
        div()
            .id(("sheet", at))
            .debug_selector(move || format!("sheet-{at}"))
            .occlude()
            .absolute()
            .left(inset)
            .right(inset)
            .top(px(top))
            // Under the next one, and shorter than the front, whose lower corners are round.
            .bottom(px(24.))
            .rounded_t(px(sizes(cx).corners * 0.9))
            .bg(colors.behind[at + 2 - lines.len()])
            .shadow(shadow(false, cx))
            .text_color(colors.muted)
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| {
                if let Some(folder) = nearest.clone() {
                    this.go_to(Step::To(Place::Folder(folder)), window, cx);
                    this.focus_pane(window, cx);
                }
            }))
            .child(self.line(at, line, room, cx))
            .when(open > 0., |sheet| {
                let child = lines.get(at + 1).and_then(|next| next.first()).cloned();
                sheet.child(self.folders_of(at, line, child, height, open, cx))
            })
            .into_any_element()
    }

    /// The names on a sheet behind, such as "Work (D:) > Clients > 2026".
    fn line(&self, sheet: usize, line: &[ItemPath], room: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let names: Vec<String> = line.iter().map(|folder| words::folder_name(folder, &self.sidebar.drives)).collect();
        let hidden = left_out(&names, room);
        let root = line.first().filter(|folder| folder.parent().is_none()).map(|root| words::root_icon(root));
        let inside = self.folders_on(line).and_then(|inside| inside.as_ref().ok());
        let count = inside.map(|inside| match inside.folders.len() {
            1 => t("window.stack.count.one").to_string(),
            many => t_with("window.stack.count.many", number(many)),
        });
        let is_open = self.fan.open.end() > 0.;
        let (last, colors) = (names.len() - 1, colors(cx));
        let mut parts: Vec<AnyElement> = Vec::new();
        for (at, (folder, name)) in line.iter().zip(names).enumerate() {
            if (1..=hidden).contains(&at) {
                if at == 1 {
                    parts.push(icon("chevron-right", px(16.)).text_color(colors.muted).into_any_element());
                    parts.push(self.hidden_button(line[1..=hidden].to_vec(), cx).into_any_element());
                }
                continue;
            }
            if at > 0 {
                parts.push(self.beside_button(at, &name, folder.clone(), cx).into_any_element());
            }
            let place = Place::Folder(folder.clone());
            let held = place.clone();
            parts.push(
                pressable(("part", sheet * 100 + at), t_with("window.stack.go", &name), cx)
                    .debug_selector(move || format!("part-{sheet}-{at}"))
                    .px(px(4.))
                    .rounded(px(6.))
                    .min_w(px(touch::target(0.)))
                    .hover(|part| part.text_color(colors.text))
                    .when(is_open && at == last, |part| {
                        part.text_color(colors.text).font_weight(gpui::FontWeight(660.))
                    })
                    .child(div().truncate().child(name))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.go_to(Step::To(place.clone()), window, cx);
                        this.focus_pane(window, cx);
                    }))
                    .map(|part| springs(part, Spot::Place(held), cx))
                    .into_any_element(),
            );
        }
        div()
            .h(px(strip()))
            .px(px(20.))
            .flex()
            .items_center()
            .gap(px(4.))
            .font_weight(gpui::FontWeight(560.))
            .children(root.map(|name| icon(name, px(17.)).text_color(colors.muted)))
            .children(parts)
            .children(count.filter(|_| is_open).map(|count| {
                div().pl(px(4.)).text_size(letters(13., cx)).font_weight(gpui::FontWeight(400.)).child(count)
            }))
    }

    /// The folders of an opened sheet, with the one we are in marked.
    fn folders_of(
        &self,
        at: usize,
        line: &[ItemPath],
        child: Option<ItemPath>,
        height: f32,
        open: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let colors = colors(cx);
        // The next sheet starts a new line of folders, and the front sheet is the open folder itself.
        let child = child.or_else(|| match self.active_panes().map(|panes| &panes.active().current().place) {
            Some(Place::Folder(folder)) => Some(folder.clone()),
            _ => None,
        });
        let list = self.folders_on(line);
        let problem = list.and_then(|list| list.as_ref().err()).map(|code| {
            let why = t(words::not_listed(code));
            div()
                .id(("folders-problem", at))
                .debug_selector(move || format!("fan-problem-{at}"))
                .role(Role::Status)
                .aria_label(why)
                .h(px(sizes(cx).row))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(14.))
                .px(px(14.))
                .child(icon("lock", px(20.)).text_color(colors.muted))
                .child(div().min_w_0().truncate().child(why))
        });
        let list = list.and_then(|list| list.as_ref().ok());
        let rows = list.into_iter().flat_map(|list| &list.folders).enumerate().map(|(row, own)| {
            let is_child = child.as_ref() == Some(own);
            let (name, place) = (words::folder_name(own, &self.sidebar.drives), Place::Folder(own.clone()));
            pressable(("folder", at * 10_000 + row), name.clone(), cx)
                .debug_selector(move || format!("fan-{at}-{row}"))
                .aria_selected(is_child)
                .h(px(sizes(cx).row))
                .flex_none()
                .gap(px(14.))
                .px(px(14.))
                .rounded(px(11.))
                .cursor_pointer()
                .text_color(colors.text)
                .font_weight(gpui::FontWeight(if is_child { 620. } else { 500. }))
                .map(|row| if is_child { row.bg(colors.selected) } else { row.hover(|row| row.bg(colors.raised)) })
                .child(folder(px(28.), cx))
                .child(div().min_w_0().truncate().child(name))
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.go_to(Step::To(place.clone()), window, cx);
                    this.focus_pane(window, cx);
                }))
        });
        div()
            .id(("folders", at))
            .role(Role::List)
            .aria_label(t("window.stack.folders"))
            .h(px((height - strip() - 4.).max(0.)))
            .px(px(10.))
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .track_scroll(&self.fan.scrolls[at])
            .opacity(open)
            .children(problem)
            .children(rows)
    }
}
