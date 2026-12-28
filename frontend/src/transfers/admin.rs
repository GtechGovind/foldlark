//! What is said about work with admin rights.

use backend_core::items::ItemPath;
use backend_engine::operations::{AdminQuestion, AdminTask};

use super::{
    confirm::{Step, Weight, danger},
    words::{fill, name, some},
};
use crate::ui::text::{number, size, t, t_with};

/// Such as "Copying 2 items as administrator".
pub fn title(task: &AdminTask) -> String {
    let (what, key) = match task {
        AdminTask::Carry { items, .. } => {
            let key = match kind(task) {
                Kind::Copy => "transfers.admin.copy",
                Kind::Rename => "transfers.admin.rename",
                _ => "transfers.admin.move",
            };
            (first_of(items), key)
        }
        AdminTask::Delete(items) => (some(items), "transfers.admin.delete"),
        AdminTask::New { name, .. } => (name.clone(), "transfers.admin.new"),
        AdminTask::TakeOwnership(item) => (name(item), "transfers.admin.take"),
        AdminTask::GiveBack(taken) => (name(&taken.path), "transfers.admin.give_back"),
    };
    t_with(key, what)
}

/// The dialogs before Windows asks, in order. They say what cannot be taken back.
pub fn steps(question: &AdminQuestion) -> Vec<Step> {
    let task = &question.task;
    let kind = kind(task);
    let (title, what) = match task {
        AdminTask::Carry { items, .. } if kind == Kind::Copy => ("transfers.ask.admin.copy", first_of(items)),
        AdminTask::Carry { items, .. } if kind == Kind::Rename => ("transfers.ask.admin.rename", first_of(items)),
        AdminTask::Carry { items, .. } => ("transfers.ask.admin.move", first_of(items)),
        AdminTask::Delete(items) => ("transfers.ask.admin.delete", some(items)),
        AdminTask::New { name, .. } => ("transfers.ask.admin.new", name.clone()),
        AdminTask::TakeOwnership(item) => ("transfers.ask.admin.take", name(item)),
        AdminTask::GiveBack(taken) => ("transfers.ask.admin.give_back", name(&taken.path)),
    };
    let mut lines = Vec::new();
    match kind {
        Kind::Take => lines.push(t("transfers.ask.admin.take.why").into()),
        Kind::GiveBack => lines.push(t("transfers.ask.admin.give_back.why").into()),
        Kind::Delete if question.counted_all => {
            let count = number(question.count as usize);
            lines.push(fill("transfers.ask.delete.count", &[&count, &size(question.bytes)]));
        }
        _ => {}
    }
    if !question.counted_all {
        lines.push(t("transfers.ask.admin.not_all_seen").into());
    }
    if question.replaces > 0 {
        lines.push(t_with("transfers.ask.admin.replaces", question.replaces));
    }
    match kind {
        Kind::Take | Kind::GiveBack => {}
        Kind::Delete => lines.push(t("transfers.ask.no_way_back").into()),
        _ => lines.push(t("transfers.ask.admin.no_undo").into()),
    }
    lines.push(t("transfers.ask.admin.next").into());

    let is_loss = kind == Kind::Delete || question.replaces > 0;
    let yes = if kind == Kind::Delete { "transfers.delete_for_good" } else { "transfers.ask.admin.yes" };
    let first = Step {
        icon: "shield",
        title: t_with(title, what),
        meaning: lines.join(" "),
        yes: t(yes),
        weight: if is_loss { Weight::ForGood } else { Weight::Little },
    };
    let sure = if kind == Kind::Delete { "transfers.danger.yes" } else { "transfers.ask.changed.yes" };
    std::iter::once(first).chain(danger(&question.dangers, sure)).collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Copy,
    Move,
    Rename,
    Delete,
    New,
    Take,
    GiveBack,
}

fn kind(task: &AdminTask) -> Kind {
    match task {
        AdminTask::Carry { moving: false, .. } => Kind::Copy,
        AdminTask::Carry { items, .. } if items.iter().all(|(from, to)| from.parent() == to.parent()) => Kind::Rename,
        AdminTask::Carry { .. } => Kind::Move,
        AdminTask::Delete(_) => Kind::Delete,
        AdminTask::New { .. } => Kind::New,
        AdminTask::TakeOwnership(_) => Kind::Take,
        AdminTask::GiveBack(_) => Kind::GiveBack,
    }
}

fn first_of(items: &[(ItemPath, ItemPath)]) -> String {
    match items {
        [(one, _)] => name(one),
        many => t_with("transfers.items", many.len()),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/transfers/admin.rs"]
mod tests;
