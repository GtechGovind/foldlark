//! How the page for renaming many items looks.

use std::ops::Range;

use backend_core::operations::rename_rules::{Capitals, DateStyle, PhotoDetail, Put, RenameStep, WhichDate};
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, FontWeight, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, Role, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
    uniform_list,
};
use gpui_component::{Disableable, input::Input, live_region::LiveRegion, scroll::Scrollbar};

use super::{
    BatchRename, head, part_title,
    rename::State,
    rename_step::{KINDS, StepBox},
};
use crate::{
    menus::{self, Menu, Row},
    transfers::problem_text,
    ui::{
        controls::{choice, component_icon, icon_button, pressable, quiet, switch, text_button},
        icons::icon,
        text::{number, t, t_with},
        theme::{colors, sizes},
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
            .child(head(self.title(), self.buttons(cx)))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .when(!is_wide, |body| body.flex_col())
                    .gap(px(24.))
                    .px(px(24.))
                    .pb(px(18.))
                    .child(self.steps(is_wide, cx))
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
            (_, 0) => t("tools.rename.nothing").into(),
            (_, 1) => t("tools.rename.one").into(),
            (_, many) => t_with("tools.rename.many", number(many)),
        }
    }

    fn buttons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let presets = text_button("rename-presets", t("tools.rename.presets"), false, cx)
            .icon(component_icon("tag"))
            .on_click(cx.listener(|page, event: &ClickEvent, window, cx| {
                menus::open(page.presets_menu(cx), event.position(), page.run.clone(), window, cx);
            }));
        let start = text_button("rename-start", t("tools.rename.start"), true, cx)
            .debug_selector(|| "rename-start".into())
            .disabled(!self.can_start())
            .on_click(cx.listener(|page, _, window, cx| page.start(window, cx)));
        let close = icon_button("tool-close", "close", t("tools.close"))
            .on_click(cx.listener(|page, _, window, cx| page.close(window, cx)));
        vec![presets.into_any_element(), start.into_any_element(), close.into_any_element()]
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
        let input = text_box(Input::new(input).aria_label(t("tools.rename.presets.name")), cx);
        Some(div().flex().flex_none().items_center().gap(px(8.)).child(input).child(save))
    }

    fn card(&self, at: usize, cx: &mut Context<Self>) -> AnyElement {
        let step = &self.steps[at];
        let id = step.id;
        let tool = |name: &'static str,
                    icon,
                    label,
                    cx: &mut Context<Self>,
                    work: fn(&mut Self, usize, &mut Window, &mut Context<Self>)| {
            icon_button(name, icon, format!("{}: {}", step.title(), t(label)))
                .size(px(30.))
                .on_click(cx.listener(move |page, _, window, cx| work(page, id, window, cx)))
        };
        let earlier =
            tool("earlier", "chevron-up", "tools.rename.earlier", cx, |page, id, _, cx| page.shift(id, false, cx));
        let later = tool("later", "chevron-down", "tools.rename.later", cx, |page, id, _, cx| page.shift(id, true, cx));
        let remove = tool("remove", "close", "tools.rename.remove", cx, Self::remove);
        let is_bad = self.names.bad_regex == Some(at) && self.state == State::Ready;
        div()
            .id(("rename-step", id))
            .role(Role::Group)
            .aria_label(step.title())
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(10.))
            .p(px(14.))
            .rounded(px(14.))
            .bg(colors(cx).background)
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(div().flex_1().font_weight(FontWeight(640.)).child(step.title()))
                    .child(earlier.disabled(at == 0))
                    .child(later.disabled(at + 1 == self.steps.len()))
                    .child(remove),
            )
            .children(boxes(step, cx))
            .children(self.choices(step, cx))
            .when(is_bad, |card| {
                let text = t("tools.rename.bad_regex");
                let note = div().id("bad-regex").role(Role::Alert).aria_label(text);
                card.child(note.text_size(px(12.5)).text_color(colors(cx).danger).child(text))
            })
            .into_any_element()
    }

    /// The switches and choices of a step, below its text boxes.
    fn choices(&self, step: &StepBox, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (page, id) = (cx.weak_entity(), step.id);
        /// Hands a new value to the step, if both are still there.
        macro_rules! change {
            ($field:ident) => {{
                let page = page.clone();
                move |value, _: &mut Window, cx: &mut App| {
                    let _ = page.update(cx, |page, cx| page.change_step(id, |step| $field(step, value), cx));
                }
            }};
        }
        let places = |place: Put, cx: &App| {
            let values = [
                (Put::Start, "tools.rename.place.start"),
                (Put::End, "tools.rename.place.end"),
                (Put::Whole, "tools.rename.place.whole"),
            ];
            choice("tools.rename.place", place, values, change!(set_place), cx).into_any_element()
        };
        match step.step {
            RenameStep::Replace { regex, match_case, .. } => {
                let regex = switch("tools.rename.regex", regex, change!(set_regex), cx);
                let match_case = switch("tools.rename.match_case", match_case, change!(set_match_case), cx);
                vec![
                    labelled("tools.rename.regex", regex).into_any_element(),
                    labelled("tools.rename.match_case", match_case).into_any_element(),
                ]
            }
            RenameStep::Text { place, .. } | RenameStep::Number { place, .. } => vec![fit(places(place, cx))],
            RenameStep::Date { date, style, place } => {
                let dates =
                    [(WhichDate::Changed, "tools.rename.date.changed"), (WhichDate::Taken, "tools.rename.date.taken")];
                let styles = [
                    (DateStyle::Day, "tools.rename.date.day"),
                    (DateStyle::Second, "tools.rename.date.second"),
                    (DateStyle::Month, "tools.rename.date.month"),
                    (DateStyle::Year, "tools.rename.date.year"),
                ];
                vec![
                    fit(choice("tools.rename.which_date", date, dates, change!(set_date), cx)),
                    fit(choice("tools.rename.date_style", style, styles, change!(set_style), cx)),
                    fit(places(place, cx)),
                ]
            }
            RenameStep::Photo { detail, place } => {
                let details = [
                    (PhotoDetail::Camera, "tools.rename.photo.camera"),
                    (PhotoDetail::Size, "tools.rename.photo.size"),
                ];
                vec![
                    fit(choice("tools.rename.photo", detail, details, change!(set_detail), cx)),
                    fit(places(place, cx)),
                ]
            }
            RenameStep::Capitals { style } => {
                let styles = [
                    (Capitals::Small, "tools.rename.capitals.small"),
                    (Capitals::Large, "tools.rename.capitals.large"),
                    (Capitals::First, "tools.rename.capitals.first"),
                    (Capitals::Words, "tools.rename.capitals.words"),
                ];
                vec![fit(choice("tools.rename.capitals", style, styles, change!(set_capitals), cx))]
            }
        }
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
        let has_keys = window.last_input_was_keyboard();
        let focused = colors.accent_text;
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .h(px(20.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .child(part_title(t("tools.rename.names"), cx))
                    .child(div().text_size(px(13.)).text_color(colors.muted).child(status.to_owned()))
                    .children(next),
            )
            .child(
                div()
                    .id("rename-list")
                    .debug_selector(|| "rename-list".into())
                    .role(Role::List)
                    .aria_label(t("tools.rename.names"))
                    .aria_size_of_set(count)
                    .tab_index(0)
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .rounded(px(11.))
                    .border_2()
                    .border_color(gpui::transparent_black())
                    .when(has_keys, |list| list.focus(move |style| style.border_color(focused)))
                    .on_key_down(cx.listener(Self::list_key))
                    .child(list)
                    .child(Scrollbar::vertical(&self.scroll)),
            )
    }

    fn list_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        const PAGE: usize = 10;
        if event.keystroke.modifiers.modified() {
            return;
        }
        let row = match event.keystroke.key.as_str() {
            "down" => self.row + 1,
            "up" => self.row.saturating_sub(1),
            "pagedown" => self.row + PAGE,
            "pageup" => self.row.saturating_sub(PAGE),
            "home" => 0,
            "end" => usize::MAX,
            _ => return,
        };
        cx.stop_propagation();
        self.go_to_row(row, cx);
    }

    fn row(&self, at: usize, cx: &App) -> AnyElement {
        let colors = colors(cx);
        let old = self.list.items()[at].path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let line = self.names.lines.get(at);
        let new = line.and_then(|line| line.name.clone()).filter(|new| *new != old);
        let note = match line {
            Some(line) if line.name.is_none() => Some(t("tools.rename.no_detail")),
            Some(line) => line.problem.map(problem_text),
            None => None,
        };
        let is_bad = line.is_some_and(|line| line.problem.is_some());
        let mut spoken = match &new {
            Some(new) => t_with("tools.rename.becomes", &old).replacen("{}", new, 1),
            None => t_with("tools.rename.stays", &old),
        };
        if let Some(note) = note {
            spoken = format!("{spoken}. {note}");
        }
        let half = || div().flex_1().min_w_0().truncate();
        div()
            .id(("rename-row", at))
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
            .child(half().text_color(colors.muted).child(old.clone()))
            .child(icon("forward", px(16.)).text_color(colors.muted))
            .child(
                half()
                    .when(new.is_some(), |name| name.font_weight(FontWeight(600.)))
                    .when(new.is_none(), |name| name.text_color(colors.muted))
                    .child(new.unwrap_or(old)),
            )
            .children(note.map(|note| {
                let color = if is_bad { colors.danger } else { colors.muted };
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(6.))
                    .text_size(px(13.))
                    .text_color(color)
                    .when(is_bad, |text| text.child(icon("alert", px(16.)).text_color(color)))
                    .child(note)
            }))
            .into_any_element()
    }
}

fn boxes(step: &StepBox, cx: &App) -> Option<Div> {
    let input = |(label, input): &(&'static str, _)| {
        let name = part_title(t(label), cx);
        let input = text_box(Input::new(input).aria_label(format!("{}: {}", step.title(), t(label))), cx);
        div().flex_1().min_w_0().flex().flex_col().gap(px(4.)).child(name).child(input)
    };
    (!step.inputs.is_empty()).then(|| div().flex().gap(px(10.)).children(step.inputs.iter().map(input)))
}

fn text_box(input: Input, cx: &App) -> Div {
    div()
        .flex_1()
        .h(px(36.))
        .flex()
        .items_center()
        .px(px(12.))
        .rounded(px(11.))
        .bg(quiet(cx))
        .child(input.appearance(false).px_0())
}

/// Something with its name at the left.
fn labelled(label: &'static str, control: impl IntoElement) -> Div {
    div().flex().flex_none().items_center().gap(px(12.)).child(div().flex_1().child(t(label))).child(control)
}

/// Keeps its own width.
fn fit(control: impl IntoElement) -> AnyElement {
    div().flex().child(control).into_any_element()
}

fn set_place(step: &mut RenameStep, new: Put) {
    if let RenameStep::Text { place, .. }
    | RenameStep::Number { place, .. }
    | RenameStep::Date { place, .. }
    | RenameStep::Photo { place, .. } = step
    {
        *place = new;
    }
}

/// One function for each choice: it changes the field when the step has it.
macro_rules! setters {
    ($($name:ident: $kind:ident.$field:ident = $type:ty;)*) => {
        $(fn $name(step: &mut RenameStep, new: $type) {
            if let RenameStep::$kind { $field, .. } = step {
                *$field = new;
            }
        })*
    };
}

setters! {
    set_regex: Replace.regex = bool;
    set_match_case: Replace.match_case = bool;
    set_date: Date.date = WhichDate;
    set_style: Date.style = DateStyle;
    set_detail: Photo.detail = PhotoDetail;
    set_capitals: Capitals.style = Capitals;
}
