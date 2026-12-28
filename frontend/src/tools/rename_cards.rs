//! The cards for the steps of a batch rename.

use backend_core::operations::rename_rules::{Capitals, DateStyle, PhotoDetail, Put, RenameStep, WhichDate};
use gpui::{
    AnyElement, App, Context, Div, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use gpui_component::{
    Disableable,
    input::{Input, InputState},
};

use super::{
    BatchRename,
    page::{labelled, part_title},
    rename::State,
    rename_step::StepBox,
};
use crate::ui::{
    controls::{choice, field, icon_button, switch},
    text::t,
    theme::{colors, letters},
};

impl BatchRename {
    pub(super) fn card(&self, at: usize, cx: &mut Context<Self>) -> AnyElement {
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
                card.child(note.text_size(letters(12.5, cx)).text_color(colors(cx).danger).child(text))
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
}

fn boxes(step: &StepBox, cx: &App) -> Option<Div> {
    let input = |(label, input): &(&'static str, Entity<InputState>)| {
        let name = part_title(t(label), cx);
        let input = field(input, Input::new(input).aria_label(format!("{}: {}", step.title(), t(label))), cx);
        div().flex_1().min_w_0().flex().flex_col().gap(px(4.)).child(name).child(input)
    };
    (!step.inputs.is_empty()).then(|| div().flex().gap(px(10.)).children(step.inputs.iter().map(input)))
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
