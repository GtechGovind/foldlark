//! Files that were cut look paler in every pane until they are pasted.

use std::collections::HashSet;

use backend_core::items::ItemPath;
use gpui::{App, Global};

#[derive(Default)]
struct CutFiles(HashSet<ItemPath>);

impl Global for CutFiles {}

/// Call it with the files of every Cut, and with none after a Copy and after pasting.
pub fn set_cut(files: Vec<ItemPath>, cx: &mut App) {
    if !files.is_empty() || has_cut(cx) {
        cx.set_global(CutFiles(files.into_iter().collect()));
        cx.refresh_windows();
    }
}

/// Without any, no row has to make its path to ask.
pub(super) fn has_cut(cx: &App) -> bool {
    cx.try_global::<CutFiles>().is_some_and(|cut| !cut.0.is_empty())
}

pub(super) fn is_cut(file: &ItemPath, cx: &App) -> bool {
    cx.try_global::<CutFiles>().is_some_and(|cut| cut.0.contains(file))
}
