//! Questions before something that is hard or impossible to take back. The safe button always has the focus.

use std::rc::Rc;

use backend_core::operations::{danger::Danger, undo::UndoProblem};
use backend_engine::operations::{DeleteQuestion, Question, Reply};
use gpui::{App, WeakEntity, Window, div, prelude::*, px};
use gpui_component::{
    WindowExt,
    button::{Button, ButtonVariants},
    dialog::DialogId,
};

use super::{
    Transfers,
    draw::text,
    words::{fill, name, size},
};
use crate::ui::text::{t, t_with};

/// One dialog. A dangerous delete needs two in a row.
pub struct Step {
    pub title: String,
    pub lines: Vec<String>,
    pub yes: &'static str,
    pub no: &'static str,
}

/// Asks all `steps`. One "no" is enough to leave everything as it is.
pub fn open(view: WeakEntity<Transfers>, id: usize, steps: Vec<Step>, window: &mut Window, cx: &mut App) -> DialogId {
    ask(view, id, Rc::new(steps), 0, window, cx)
}

fn ask(
    view: WeakEntity<Transfers>,
    id: usize,
    steps: Rc<Vec<Step>>,
    at: usize,
    window: &mut Window,
    cx: &mut App,
) -> DialogId {
    let answer = {
        let view = view.clone();
        move |reply, window: &mut Window, cx: &mut App| {
            // The window may be closing.
            let _ = view.update(cx, |view, cx| view.answer(id, reply, window, cx));
        }
    };
    let safe = cx.focus_handle();
    let focus = safe.clone();
    let dialog = window.open_alert_dialog(cx, move |dialog, _, _| {
        let Some(step) = steps.get(at) else { return dialog };
        let (on_no, on_enter, on_escape, on_yes) = (answer.clone(), answer.clone(), answer.clone(), answer.clone());
        let (view, steps_left) = (view.clone(), steps.clone());
        let no = Button::new("transfers-no")
            .primary()
            .h(px(36.))
            .label(step.no)
            .track_focus(&safe)
            .debug_selector(|| "transfers-no".into())
            .on_click(move |_, window, cx| on_no(Reply::No, window, cx));
        let yes = Button::new("transfers-yes")
            .danger()
            .outline()
            .h(px(36.))
            .label(step.yes)
            .debug_selector(|| "transfers-yes".into())
            .on_click(move |_, window, cx| {
                if at + 1 < steps_left.len() {
                    window.close_dialog(cx);
                    let next = ask(view.clone(), id, steps_left.clone(), at + 1, window, cx);
                    // The window may be closing.
                    let _ = view.update(cx, |view, _| {
                        if let Some(work) = view.work(id) {
                            work.dialog = Some(next);
                        }
                    });
                } else {
                    on_yes(Reply::Yes, window, cx);
                }
            });
        let lines = step.lines.iter().enumerate().map(|(at, line)| text(("transfers-ask", at), line.clone()));
        dialog
            .title(step.title.clone())
            .description(div().flex().flex_col().gap(px(6.)).children(lines))
            .footer(div().flex().justify_end().gap(px(8.)).child(no).child(yes))
            // Enter and Escape are "no" too, wherever the focus is.
            .on_ok(move |_, window, cx| {
                on_enter(Reply::No, window, cx);
                false
            })
            .on_cancel(move |_, window, cx| {
                on_escape(Reply::No, window, cx);
                false
            })
    });
    focus.focus(window, cx);
    dialog
}

/// The dialogs for a yes or no question, in order.
pub fn steps(question: &Question) -> Vec<Step> {
    let step = |title, lines, yes| Step { title, lines, yes: t(yes), no: t("transfers.cancel") };
    match question {
        Question::Delete(delete) => delete_steps(delete),
        Question::EmptyRecycleBin => vec![step(
            t("transfers.ask.empty_bin").into(),
            vec![t("transfers.ask.no_way_back").into()],
            "transfers.ask.empty_bin.yes",
        )],
        Question::Undo { problem: UndoProblem::FolderMissing, count, example } => vec![step(
            t_with("transfers.ask.folder_missing", name(example)),
            vec![t_with("transfers.ask.folder_missing.why", count)],
            "transfers.ask.folder_missing.yes",
        )],
        Question::Undo { count, example, .. } => vec![step(
            t_with("transfers.ask.changed", name(example)),
            vec![t_with("transfers.ask.changed.why", count)],
            "transfers.ask.changed.yes",
        )],
        // It has its own card with both files.
        Question::Conflict { .. } => Vec::new(),
    }
}

fn delete_steps(delete: &DeleteQuestion) -> Vec<Step> {
    let what = if delete.chosen == 1 { name(&delete.example) } else { t_with("transfers.items", delete.chosen) };
    let mut lines = Vec::new();
    if delete.permanent {
        let key = if delete.counted_all { "transfers.ask.delete.count" } else { "transfers.ask.delete.count_more" };
        lines.push(fill(key, &[&delete.count, &size(delete.bytes)]));
        if delete.no_bin {
            lines.push(t("transfers.ask.delete.no_bin").into());
        }
        lines.push(t("transfers.ask.no_way_back").into());
    } else {
        lines.push(t("transfers.ask.delete.to_bin").into());
    }
    let (title, yes) = if delete.permanent {
        ("transfers.ask.delete.for_good", "transfers.delete_for_good")
    } else {
        ("transfers.ask.delete", "transfers.ask.delete.yes")
    };
    let no = t("transfers.cancel");
    let mut steps = vec![Step { title: t_with(title, &what), lines, yes: t(yes), no }];
    if !delete.dangers.is_empty() {
        let reason = |danger: &Danger| {
            t(match danger {
                Danger::WholeDrive => "transfers.danger.whole_drive",
                Danger::SystemFolder => "transfers.danger.system_folder",
                Danger::ProgramFolder => "transfers.danger.program_folder",
                Danger::UserFolder => "transfers.danger.user_folder",
                Danger::ManyItems => "transfers.danger.many_items",
            })
            .to_string()
        };
        let lines = delete.dangers.iter().map(reason).collect();
        steps.push(Step { title: t("transfers.danger").into(), lines, yes: t("transfers.danger.yes"), no });
    }
    steps
}
