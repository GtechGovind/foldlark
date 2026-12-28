//! How the page with the rules of a folder looks.

use std::ops::Range;

use backend_core::items::ItemPath;
use backend_engine::rules::{ENDING, MONTH, RuleProblem, SortRule, YEAR};
use gpui::{
    AnyElement, App, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, Role,
    ScrollStrategy, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, uniform_list,
};
use gpui_component::{
    Disableable,
    input::{Input, InputState},
    live_region::LiveRegion,
    scroll::Scrollbar,
};

use super::{
    RulesPage,
    page::{head, labelled, list_box, part_title, row_for},
    rules::{Card, Found},
};
use crate::{
    app::Command,
    transfers,
    ui::{
        controls::{component_icon, field, icon_button, switch, text_button},
        icons::icon,
        text::{number, t, t_with, t_with_both},
        theme::{colors, letters, sizes},
    },
};

const RULES_WIDTH: f32 = 470.;
/// In a narrower window the rules lie above the files.
const ROOM: f32 = 1180.;
/// What the buttons below the folder put in.
const MARKS: [(&str, &str); 3] =
    [("tools.rules.year", YEAR), ("tools.rules.month", MONTH), ("tools.rules.ending", ENDING)];

impl Render for RulesPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_wide = f32::from(window.viewport_size().width) >= ROOM;
        let folder = self.folder.file_name().unwrap_or(self.folder.as_os_str()).to_string_lossy();
        let title = t_with("tools.rules", folder);
        let status = self.status();
        let sort = text_button("rules-sort", t("tools.rules.sort"), true, cx)
            .disabled(!self.can_sort(cx))
            .on_click(cx.listener(|page, _, window, cx| page.sort(window, cx)));
        let save = text_button("rules-save", t("tools.rules.save"), false, cx)
            .disabled(!self.can_save(cx))
            .on_click(cx.listener(|page, _, window, cx| page.save(window, cx)));
        let close = icon_button("tool-close", "close", t("tools.close"))
            .on_click(cx.listener(|page, _, window, cx| (page.run)(Command::CloseCover, window, cx)));
        let buttons = vec![save.into_any_element(), sort.into_any_element(), close.into_any_element()];
        div()
            .id("folder-rules")
            .role(Role::Main)
            .aria_label(title.clone())
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .text_color(colors(cx).text)
            .child(head(title, buttons, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .when(!is_wide, |body| body.flex_col())
                    .gap(px(24.))
                    .px(px(24.))
                    .pb(px(18.))
                    .child(self.rules(is_wide, cx))
                    .child(self.files(&status, window, cx)),
            )
            .child(LiveRegion::new("rules-status", status).absolute().size_0().overflow_hidden())
    }
}

impl RulesPage {
    /// What the rules would do now, in a few words.
    fn status(&self) -> String {
        match &self.found {
            Found::Looking => t("tools.rules.looking").into(),
            Found::Failed(code) => transfers::error(code).into(),
            Found::Trial(trial) => match trial.lines.iter().filter(|line| line.to.is_ok()).count() {
                0 => t("tools.rules.nothing").into(),
                1 => t("tools.rules.one").into(),
                many => t_with("tools.rules.many", number(many)),
            },
        }
    }

    fn rules(&self, is_wide: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let cards: Vec<_> = self.cards.iter().enumerate().map(|(at, card)| self.card(at, card, cx)).collect();
        let add = text_button("rules-add", t("tools.rules.add"), false, cx).icon(component_icon("plus")).on_click(
            cx.listener(|page, _, window, cx| {
                page.add(SortRule::default(), window, cx);
                if let Some(card) = page.cards.last() {
                    card.names.update(cx, |input, cx| input.focus(window, cx));
                }
            }),
        );
        let this = cx.weak_entity();
        let as_they_arrive = move |is_on: bool, _: &mut Window, cx: &mut App| {
            // The page may be closed by now.
            let _ = this.update(cx, |page, cx| {
                page.as_they_arrive = is_on;
                cx.notify();
            });
        };
        div()
            .id("rules-list")
            .role(Role::Group)
            .aria_label(t("tools.rules.rules"))
            .flex()
            .flex_col()
            .gap(px(12.))
            .overflow_y_scroll()
            .when(is_wide, |rules| rules.w(px(RULES_WIDTH)).flex_none())
            .when(!is_wide, |rules| rules.max_h(gpui::relative(0.5)).flex_none())
            .child(part_title(t("tools.rules.rules"), cx))
            .children(cards)
            .child(div().flex().flex_none().child(add))
            .child(labelled(
                "tools.rules.as_they_arrive",
                switch("tools.rules.as_they_arrive", self.as_they_arrive, as_they_arrive, cx),
            ))
    }

    fn card(&self, at: usize, card: &Card, cx: &mut Context<Self>) -> AnyElement {
        let (id, rule) = (card.id, card.rule(cx));
        let problem = rule.problem().filter(|_| rule != SortRule::default());
        let input =
            |input: &Entity<InputState>, label, cx: &App| field(input, Input::new(input).aria_label(t(label)), cx);
        let row = || div().flex().flex_none().items_center().gap(px(10.));
        let named = if rule.names.is_empty() { t("tools.rules.new").to_owned() } else { rule.names };
        let up = (at > 0).then(|| {
            icon_button(("rule-up", id), "up", t_with("tools.rules.up", &named))
                .on_click(cx.listener(move |page, _, _, cx| page.move_up(id, cx)))
        });
        let remove = icon_button(("rule-remove", id), "trash", t_with("tools.rules.remove", &named))
            .on_click(cx.listener(move |page, _, window, cx| page.remove(id, window, cx)));
        let choose = icon_button(("rule-choose", id), "folder-open", t("tools.rules.choose"))
            .on_click(cx.listener(move |page, _, window, cx| page.choose(id, window, cx)));
        let marks = MARKS.into_iter().enumerate().map(|(at, (label, mark))| {
            text_button(("rule-mark", id * MARKS.len() + at), t(label), false, cx)
                .icon(component_icon("plus"))
                .on_click(cx.listener(move |page, _, window, cx| page.add_mark(id, mark, window, cx)))
        });
        let marks: Vec<_> = marks.collect();
        div()
            .id(("folder-rule", id))
            .role(Role::Group)
            .aria_label(named)
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(10.))
            .p(px(14.))
            .rounded(px(14.))
            .bg(colors(cx).background)
            .child(row().child(input(&card.names, "tools.rules.names", cx)).children(up).child(remove))
            .child(row().child(input(&card.to, "tools.rules.to", cx)).child(choose))
            .child(row().flex_wrap().children(marks))
            .when_some(problem, |card, problem| {
                let text = t(problem_key(problem));
                let note = div().id("rule-problem").role(Role::Alert).aria_label(text);
                card.child(note.text_size(letters(12.5, cx)).text_color(colors(cx).danger).child(text))
            })
            .into_any_element()
    }

    fn files(&self, status: &str, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let count = if let Found::Trial(trial) = &self.found { trial.lines.len() } else { 0 };
        let rows =
            cx.processor(|page, rows: Range<usize>, _, cx| rows.filter_map(|at| page.file(at, cx)).collect::<Vec<_>>());
        let list = uniform_list("rules-rows", count, rows).track_scroll(&self.scroll).size_full();
        let is_failed = matches!(self.found, Found::Failed(_));
        let color = if is_failed { colors(cx).danger } else { colors(cx).muted };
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
                    .child(part_title(t("tools.rules.files"), cx))
                    .child(div().text_size(letters(13., cx)).text_color(color).child(status.to_owned())),
            )
            .child(
                list_box("rules-files", t("tools.rules.files"), count, window, cx)
                    .on_key_down(cx.listener(move |page, event, _, cx| {
                        if let Some(row) = row_for(event, page.row) {
                            cx.stop_propagation();
                            page.row = row.min(count.saturating_sub(1));
                            page.scroll.scroll_to_item(page.row, ScrollStrategy::Nearest);
                            cx.notify();
                        }
                    }))
                    .child(list)
                    .child(Scrollbar::vertical(&self.scroll)),
            )
    }

    fn file(&self, at: usize, cx: &App) -> Option<AnyElement> {
        let Found::Trial(trial) = &self.found else { return None };
        let (line, colors) = (trial.lines.get(at)?, colors(cx));
        let name = line.from.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let (to, color, sign) = match &line.to {
            Ok(to) => (self.short(to), colors.text, "forward"),
            Err("circle") => (t("tools.rules.circle").to_owned(), colors.danger, "alert"),
            Err(code) => (transfers::error(code).to_owned(), colors.danger, "alert"),
        };
        let spoken = match &line.to {
            Ok(_) => t_with_both("tools.rules.goes", &name, &to),
            Err(_) => format!("{name}. {to}"),
        };
        let half = || div().flex_1().min_w_0().truncate();
        let row = div()
            .id(("rules-row", at))
            .role(Role::ListItem)
            .aria_label(spoken)
            .w_full()
            .h(px(sizes(cx).row))
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(14.))
            .rounded(px(11.))
            .when(at == self.row, |row| row.bg(colors.raised))
            .child(half().child(name))
            .child(icon(sign, px(16.)).text_color(if sign == "alert" { color } else { colors.muted }))
            .child(half().text_color(color).font_weight(FontWeight(600.)).child(to));
        Some(row.into_any_element())
    }

    /// The folder of the new path, without the part that the open folder has too.
    fn short(&self, to: &ItemPath) -> String {
        let folder = to.parent().unwrap_or(to);
        folder.strip_prefix(&self.folder).unwrap_or(folder).to_string_lossy().into_owned()
    }
}

fn problem_key(problem: RuleProblem) -> &'static str {
    match problem {
        RuleProblem::NoNames => "tools.rules.problem.no_names",
        RuleProblem::BadRegex => "tools.rules.problem.bad_regex",
        RuleProblem::NoTarget => "tools.rules.problem.no_target",
        RuleProblem::BadTarget => "tools.rules.problem.bad_target",
    }
}
