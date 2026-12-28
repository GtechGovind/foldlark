//! One step of a batch rename on the screen, with its text boxes.

use backend_core::operations::rename_rules::{Capitals, DateStyle, PhotoDetail, Put, RenameStep, WhichDate};
use gpui::{AppContext, Context, Entity, Subscription, Window};
use gpui_component::input::{InputEvent, InputState};

use super::BatchRename;
use crate::ui::text::t;

type NewStep = fn() -> RenameStep;

/// The kinds of steps, in the order of the menu: icon, name and what a new one does.
pub(super) const KINDS: [(&str, &str, NewStep); 6] = [
    ("replace", "tools.rename.replace", || RenameStep::Replace {
        find: String::new(),
        with: String::new(),
        regex: false,
        match_case: false,
    }),
    ("edit", "tools.rename.text", || RenameStep::Text { text: String::new(), place: Put::End }),
    ("list", "tools.rename.number", || RenameStep::Number { start: 1, step: 1, digits: 2, place: Put::End }),
    ("calendar", "tools.rename.date", || RenameStep::Date {
        date: WhichDate::Changed,
        style: DateStyle::Day,
        place: Put::Start,
    }),
    ("image", "tools.rename.photo", || RenameStep::Photo { detail: PhotoDetail::Camera, place: Put::End }),
    ("sort-name", "tools.rename.capitals", || RenameStep::Capitals { style: Capitals::Small }),
];

pub(super) struct StepBox {
    pub id: usize,
    pub step: RenameStep,
    pub inputs: Vec<(&'static str, Entity<InputState>)>,
    _events: Vec<Subscription>,
}

impl StepBox {
    pub fn new(id: usize, step: RenameStep, window: &mut Window, cx: &mut Context<BatchRename>) -> Self {
        let is_number = matches!(step, RenameStep::Number { .. });
        let mut events = Vec::new();
        let inputs = texts(&step).into_iter().enumerate().map(|(at, (label, text))| {
            let input = cx.new(|cx| {
                let input = InputState::new(window, cx).default_value(text).placeholder(t(label));
                if is_number { input.validate(|text, _| text.len() < 10 && is_digits(text)) } else { input }
            });
            events.push(cx.subscribe(&input, move |page, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = input.read(cx).value();
                    page.change_step(id, |step| set_text(step, at, &text), cx);
                }
            }));
            (label, input)
        });
        let inputs = inputs.collect();
        Self { id, step, inputs, _events: events }
    }

    pub fn title(&self) -> &'static str {
        t(match &self.step {
            RenameStep::Replace { .. } => "tools.rename.replace",
            RenameStep::Text { .. } => "tools.rename.text",
            RenameStep::Number { .. } => "tools.rename.number",
            RenameStep::Date { .. } => "tools.rename.date",
            RenameStep::Photo { .. } => "tools.rename.photo",
            RenameStep::Capitals { .. } => "tools.rename.capitals",
        })
    }
}

fn is_digits(text: &str) -> bool {
    text.bytes().all(|letter| letter.is_ascii_digit())
}

/// What the text boxes of a step hold, with their names.
fn texts(step: &RenameStep) -> Vec<(&'static str, String)> {
    match step {
        RenameStep::Replace { find, with, .. } => {
            vec![("tools.rename.find", find.clone()), ("tools.rename.with", with.clone())]
        }
        RenameStep::Text { text, .. } => vec![("tools.rename.text", text.clone())],
        RenameStep::Number { start, step, digits, .. } => vec![
            ("tools.rename.start_at", start.to_string()),
            ("tools.rename.step", step.to_string()),
            ("tools.rename.digits", digits.to_string()),
        ],
        RenameStep::Date { .. } | RenameStep::Photo { .. } | RenameStep::Capitals { .. } => Vec::new(),
    }
}

fn set_text(step: &mut RenameStep, at: usize, text: &str) {
    // An empty box counts as 1 while the user types a new number.
    let number = text.parse().unwrap_or(1);
    match (step, at) {
        (RenameStep::Replace { find, .. }, 0) => *find = text.into(),
        (RenameStep::Replace { with, .. }, _) => *with = text.into(),
        (RenameStep::Text { text: now, .. }, _) => *now = text.into(),
        (RenameStep::Number { start, .. }, 0) => *start = number,
        (RenameStep::Number { step, .. }, 1) => *step = number,
        // A name has room for no more.
        (RenameStep::Number { digits, .. }, _) => *digits = number.min(99) as u8,
        _ => {}
    }
}
