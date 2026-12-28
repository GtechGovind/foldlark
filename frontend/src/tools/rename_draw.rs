//! How the page for renaming many items looks.

use std::ops::Range;

use backend_core::{items::ItemKind, operations::rename_rules::RenameStep};
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    Role, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, uniform_list,
};
use gpui_component::{Disableable, input::Input, live_region::LiveRegion, scroll::Scrollbar};

use super::{
    BatchRename,
    page::{head, labelled, list_box, part_title, row_for},
    rename::State,
    rename_step::KINDS,
};
use crate::{
    files::words::pretends,
    menus::{self, Menu, Row},
    transfers,
    ui::{
        controls::{component_icon, field, icon_button, pressable, switch, text_button},
        icons::icon,
        text::{number, t, t_with, t_with_both},
        theme::{colors, letters, sizes},
    },
};

const STEPS_WIDTH: f32 = 410.;
/// In a narrower window the steps lie above the names.
const ROOM: f32 = 1180.;

impl Render for BatchRename {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_wide = f32::from(window.viewport_size().width) >= ROOM;
        let status = self.status();
        div()
            .id("batch-rename")
            .role(Role::Main)
            .aria_label(self.title())
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .text_color(colors(cx).text)
            .child(head(self.title(), self.buttons(cx), cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .when(!is_wide, |body| body.flex_col())
                    .gap(px(24.))
                    .px(px(24.))
                    .pb(px(18.))
                    .map(|body| match &self.text {
                        Some(text) => body.child(self.text_view(text, cx)),
                        None => body.child(self.steps(is_wide, cx)),
                    })
                    .child(self.new_names(&status, window, cx)),
            )
            .child(LiveRegion::new("rename-status", status).absolute().size_0().overflow_hidden())
    }
}

impl BatchRename {
    fn title(&self) -> String {
        t_with("tools.rename", number(self.list.items().len()))
    }

    /// What the steps do now, in a few words.
    fn status(&self) -> String {
        match (self.state, self.names.changed) {
            (State::Renaming, _) => t("tools.rename.running").into(),
            (State::Reading(done, all), _) => {
                t_with("tools.rename.reading", number(done)).replacen("{}", &number(all), 1)
            }
            _ if self.names.bad_regex.is_some() => t("tools.rename.bad_regex").into(),
            _ if self.names.other_count.is_some() => t_with(
                "tools.rename.other_count",
                number(self.names.other_count.unwrap_or_default()),
            )
            .replacen("{}", &number(self.list.items().len()), 1),
            (_, 0) => t("tools.rename.nothing").into(),
            (_, 1) => t("tools.rename.one").into(),
            (_, many) => t_with("tools.rename.many", number(many)),
        }
    }

    fn buttons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let is_text = self.text.is_some();
        let as_text = text_button(
            "rename-as-text",
            t(if is_text { "tools.rename.with_steps" } else { "tools.rename.as_text" }),
            false,
            cx,
        )
        .icon(component_icon("edit"))
        .disabled(self.state == State::Renaming)
        .on_click(cx.listener(|page, _, window, cx| match page.text {
            Some(_) => page.leave_text(window, cx),
            None => page.edit_as_text(window, cx),
        }));
        let presets = text_button("rename-presets", t("tools.rename.presets"), false, cx)
            .icon(component_icon("list"))
            .on_click(cx.listener(|page, event: &ClickEvent, window, cx| {
                menus::open(page.presets_menu(cx), event.position(), page.run.clone(), window, cx);
            }));
        let start = text_button("rename-start", t("tools.rename.start"), true, cx)
            .debug_selector(|| "rename-start".into())
            .disabled(!self.can_start())
            .on_click(cx.listener(|page, _, window, cx| page.start(window, cx)));
        let close = icon_button("tool-close", "close", t("tools.close"))
            .on_click(cx.listener(|page, _, window, cx| page.close(window, cx)));
        // The steps are not on the page while the names are text.
        let presets = (!is_text).then(|| presets.into_any_element());
        let buttons = [Some(as_text.into_any_element()), presets, Some(start.into_any_element())];
        buttons.into_iter().flatten().chain([close.into_any_element()]).collect()
    }

    fn steps(&self, is_wide: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let cards: Vec<_> = (0..self.steps.len()).map(|at| self.card(at, cx)).collect();
        let add = text_button("rename-add", t("tools.rename.add"), false, cx).icon(component_icon("plus")).on_click(
            cx.listener(|page, event: &ClickEvent, window, cx| {
                menus::open(page.add_menu(cx), event.position(), page.run.clone(), window, cx);
            }),
        );
        let this = cx.weak_entity();
        let with_ending = move |is_on: bool, _: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |page, cx| {
                page.with_ending = is_on;
                page.look_again(cx);
            });
        };
        div()
            .id("rename-steps")
            .role(Role::Group)
            .aria_label(t("tools.rename.steps"))
            .flex()
            .flex_col()
            .gap(px(12.))
            .overflow_y_scroll()
            .when(is_wide, |steps| steps.w(px(STEPS_WIDTH)).flex_none())
            .when(!is_wide, |steps| steps.max_h(gpui::relative(0.5)).flex_none())
            .child(part_title(t("tools.rename.steps"), cx))
            .children(cards)
            .child(div().flex().flex_none().child(add))
            .child(labelled(
                "tools.rename.with_ending",
                switch("tools.rename.with_ending", self.with_ending, with_ending, cx),
            ))
            .children(self.name_box(cx))
    }

    fn add_menu(&self, cx: &mut Context<Self>) -> Menu {
        let row = |(icon, label, step): (&'static str, &'static str, fn() -> RenameStep)| {
            let page = cx.weak_entity();
            Row::run(icon, label, move |window, cx| {
                // The page may be closed by now.
                let _ = page.update(cx, |page, cx| page.add(step(), window, cx));
            })
        };
        Menu::new(vec![KINDS.map(row).into()])
    }

    fn name_box(&self, cx: &mut Context<Self>) -> Option<Div> {
        let (input, _) = self.saving.as_ref()?;
        let save = text_button("rename-save", t("tools.rename.presets.keep"), true, cx)
            .disabled(!self.has_name(cx))
            .on_click(cx.listener(|page, _, window, cx| page.save(window, cx)));
        let input = field(input, Input::new(input).aria_label(t("tools.rename.presets.name")), cx);
        Some(div().flex().flex_none().items_center().gap(px(8.)).child(input).child(save))
    }

    fn new_names(&self, status: &str, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let problems = self.names.problems;
        let next = (problems > 0).then(|| {
            let text = match problems {
                1 => t("tools.rename.problem").to_owned(),
                many => t_with("tools.rename.problems", number(many)),
            };
            pressable("rename-problems", text.clone(), cx)
                .debug_selector(|| "rename-problems".into())
                .gap(px(6.))
                .px(px(8.))
                .rounded(px(8.))
                .cursor_pointer()
                .text_color(colors.danger)
                .child(icon("alert", px(16.)).text_color(colors.danger))
                .child(text)
                .on_click(cx.listener(|page, _, _, cx| page.next_problem(cx)))
        });
        let rows = cx.processor(|page, rows: Range<usize>, _, cx| rows.map(|at| page.row(at, cx)).collect::<Vec<_>>());
        let count = self.list.items().len();
        let list = uniform_list("rename-rows", count, rows).track_scroll(&self.scroll).size_full();
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .min_h(px(20.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .child(part_title(t("tools.rename.names"), cx))
                    .child(div().text_size(letters(13., cx)).text_color(colors.muted).child(status.to_owned()))
                    .children(next),
            )
            .child(
                list_box("rename-list", t("tools.rename.names"), count, window, cx)
                    .on_key_down(cx.listener(|page, event, _, cx| {
                        if let Some(row) = row_for(event, page.row) {
                            cx.stop_propagation();
                            page.go_to_row(row, cx);
                        }
                    }))
                    .child(list)
                    .child(Scrollbar::vertical(&self.scroll)),
            )
    }

    fn row(&self, at: usize, cx: &App) -> AnyElement {
        let colors = colors(cx);
        let item = &self.list.items()[at];
        let old = item.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let line = self.names.lines.get(at);
        let new = line.and_then(|line| line.name.clone()).filter(|new| *new != old);
        let note = match line {
            Some(line) if line.name.is_none() => Some(t("tools.rename.no_detail")),
            Some(line) => line.problem.map(transfers::error),
            None => None,
        };
        // A name that pretends can be given, but the user should see it here as in the folder.
        let is_file = item.kind == ItemKind::File;
        let warning = is_file.then(|| pretends(new.as_ref().unwrap_or(&old))).flatten();
        let is_bad = line.is_some_and(|line| line.problem.is_some()) || (note.is_none() && warning.is_some());
        let note = note.or(warning);
        let mut spoken = match &new {
            Some(new) => t_with_both("tools.rename.becomes", &old, new),
            None => t_with("tools.rename.stays", &old),
        };
        if let Some(note) = note {
            spoken = format!("{spoken}. {note}");
        }
        let half = || div().flex_1().min_w_0().truncate().text_ellipsis_middle();
        // All rows are equally high, so a clash makes room below every name.
        let is_high = self.names.problems > 0;
        let names = div()
            .debug_selector(|| format!("rename-names-{at}"))
            .min_w_0()
            .when(!is_high, |names| names.flex_1())
            .flex()
            .items_center()
            .gap(px(12.))
            .child(half().text_color(colors.muted).child(old.clone()))
            .child(icon("forward", px(16.)).text_color(colors.muted))
            .child(
                half()
                    .when(new.is_some(), |name| name.font_weight(FontWeight(600.)))
                    .when(new.is_none(), |name| name.text_color(colors.muted))
                    .child(new.unwrap_or(old)),
            );
        div()
            .id(("rename-row", at))
            .role(Role::ListItem)
            .aria_label(spoken)
            .w_full()
            .h(px(sizes(cx).row + if is_high { 20. } else { 0. }))
            .flex()
            .map(|row| if is_high { row.flex_col().justify_center() } else { row.items_center().gap(px(12.)) })
            .px(px(14.))
            .rounded(px(11.))
            .when(at == self.row, |row| row.bg(colors.raised))
            .child(names)
            .children(note.map(|note| {
                let color = if is_bad { colors.danger } else { colors.muted };
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(6.))
                    .text_size(letters(13., cx))
                    .text_color(color)
                    .when(is_bad, |text| text.child(icon("alert", px(16.)).text_color(color)))
                    .child(note)
            }))
            .into_any_element()
    }
}
