//! Questions before something that is hard or impossible to take back. The safe button always has the focus.

use std::rc::Rc;

use backend_core::operations::{danger::Danger, undo::UndoProblem};
use backend_engine::operations::{DeleteQuestion, Question, Reply};
use gpui::{App, IntoElement, WeakEntity, Window, div, prelude::*, px};
use gpui_component::{WindowExt, button::Button, dialog::DialogId};

use super::{
    Transfers, admin,
    parts::{question, sheet},
    words::{self, fill, name},
};
use crate::ui::{
    controls::text_button,
    text::{number, size, t, t_with},
    theme::colors,
};

pub const WIDTH: f32 = 430.;

/// One dialog. A dangerous delete needs two in a row.
pub struct Step {
    pub icon: &'static str,
    pub title: String,
    pub meaning: String,
    pub yes: &'static str,
    pub weight: Weight,
}

/// How much is lost with a "yes".
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    /// It can be taken back.
    Little,
    ForGood,
    /// Asked a second time, with "no" as the main button.
    Danger,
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
    let dialog = window.open_dialog(cx, move |dialog, _, cx| {
        let Some(step) = steps.get(at) else { return dialog };
        let (on_no, on_enter, on_escape, on_yes) = (answer.clone(), answer.clone(), answer.clone(), answer.clone());
        let (view, steps_left) = (view.clone(), steps.clone());
        let colors = colors(cx);
        let no = text_button("transfers-no", t("transfers.cancel"), step.weight == Weight::Danger, cx)
            .track_focus(&safe)
            .debug_selector(|| "transfers-no".into())
            .on_click(move |_, window, cx| on_no(Reply::No, window, cx));
        let yes = text_button("transfers-yes", step.yes, step.weight == Weight::Little, cx)
            .when(step.weight == Weight::ForGood, |button| button.bg(colors.danger).text_color(colors.on_accent))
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
        let color = if step.weight == Weight::Little { colors.accent_text } else { colors.danger };
        let head = question(step.icon, color, step.title.clone(), step.meaning.clone(), cx);
        sheet(dialog, WIDTH, 24., step.title.clone(), body(head, None::<gpui::Div>, [no, yes]), cx)
            .centered()
            .overlay_closable(false)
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

/// A question with its buttons at the right below it.
pub fn body<const N: usize>(
    head: impl IntoElement,
    extra: Option<impl IntoElement>,
    buttons: [Button; N],
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(20.))
        .child(head)
        .children(extra)
        .child(div().flex().flex_wrap().justify_end().gap(px(10.)).children(buttons))
}

/// The dialogs for a yes or no question, in order.
pub fn steps(question: &Question) -> Vec<Step> {
    match question {
        Question::Delete(delete) => delete_steps(delete),
        Question::Admin(question) => admin::steps(question),
        Question::EmptyRecycleBin => vec![Step {
            icon: "trash",
            title: t("transfers.ask.empty_bin").into(),
            meaning: t("transfers.ask.empty_bin.why").into(),
            yes: t("transfers.ask.empty_bin.yes"),
            weight: Weight::ForGood,
        }],
        Question::Download(download) => vec![Step {
            icon: "download",
            title: t("transfers.ask.download").into(),
            meaning: words::download(download),
            yes: t("transfers.ask.download.yes"),
            weight: Weight::Little,
        }],
        Question::Undo { problem: UndoProblem::FolderMissing, count, example } => vec![Step {
            icon: "folder-plus",
            title: t_with("transfers.ask.folder_missing", name(example)),
            meaning: t_with("transfers.ask.folder_missing.why", count),
            yes: t("transfers.ask.folder_missing.yes"),
            weight: Weight::Little,
        }],
        Question::Undo { count, example, .. } => vec![Step {
            icon: "warning",
            title: t_with("transfers.ask.changed", name(example)),
            meaning: t_with("transfers.ask.changed.why", count),
            yes: t("transfers.ask.changed.yes"),
            weight: Weight::Danger,
        }],
        Question::LargeArchive { archive } => vec![Step {
            icon: "warning",
            title: t_with("transfers.ask.large", name(archive)),
            meaning: t("transfers.ask.large.why").into(),
            yes: t("transfers.ask.large.yes"),
            weight: Weight::Danger,
        }],
        // They have their own dialogs.
        Question::Conflict { .. } | Question::Password { .. } => Vec::new(),
    }
}

fn delete_steps(delete: &DeleteQuestion) -> Vec<Step> {
    let what = if delete.chosen == 1 { name(&delete.example) } else { t_with("transfers.items", delete.chosen) };
    let count = number(delete.count as usize);
    let mut lines = Vec::new();
    if delete.permanent {
        let key = if delete.counted_all { "transfers.ask.delete.count" } else { "transfers.ask.delete.count_more" };
        // One file has nothing inside.
        lines.push(match delete.count {
            1 => t_with("transfers.ask.delete.size", size(delete.bytes)),
            _ => fill(key, &[&count, &size(delete.bytes)]),
        });
        if delete.no_bin {
            lines.push(t("transfers.ask.delete.no_bin").into());
        }
        lines.push(t("transfers.ask.no_way_back").into());
    } else if delete.counted_all && delete.count > delete.chosen as u64 {
        lines.push(t_with("transfers.ask.delete.to_bin_with", number(delete.count as usize - delete.chosen)));
    } else {
        lines.push(t("transfers.ask.delete.to_bin").into());
    }
    let (title, yes, icon, weight) = if delete.permanent {
        ("transfers.ask.delete.for_good", "transfers.delete_for_good", "shredder", Weight::ForGood)
    } else {
        ("transfers.ask.delete", "transfers.ask.delete.yes", "trash", Weight::Little)
    };
    let mut steps = vec![Step { icon, title: t_with(title, &what), meaning: lines.join(" "), yes: t(yes), weight }];
    steps.extend(danger(&delete.dangers, "transfers.danger.yes"));
    steps
}

/// The second question, when there is a reason for one.
pub fn danger(dangers: &[Danger], yes: &'static str) -> Option<Step> {
    let reason = |danger: &Danger| {
        t(match danger {
            Danger::WholeDrive => "transfers.danger.whole_drive",
            Danger::SystemFolder => "transfers.danger.system_folder",
            Danger::ProgramFolder => "transfers.danger.program_folder",
            Danger::UserFolder => "transfers.danger.user_folder",
            Danger::ManyItems => "transfers.danger.many_items",
        })
    };
    (!dangers.is_empty()).then(|| Step {
        icon: "warning",
        title: t("transfers.danger").into(),
        meaning: dangers.iter().map(reason).collect::<Vec<_>>().join(" "),
        yes: t(yes),
        weight: Weight::Danger,
    })
}
