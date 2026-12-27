//! Copies, moves, deletes and undo: questions, progress and history.

use crate::app::FileWork;
use gpui::{Context, IntoElement, Render, Window, div};

use crate::app::Run;

/// The panel at the bottom right. Empty when nothing runs.
pub struct Transfers {}

impl Transfers {
    pub fn new(_run: Run, _window: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self {}
    }

    /// Asks what must be asked, then does the work and shows its progress.
    pub fn start(&mut self, _work: FileWork, _window: &mut Window, _cx: &mut Context<Self>) {}

    pub fn show_history(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}

    pub fn can_undo(&self) -> bool {
        false
    }

    pub fn can_redo(&self) -> bool {
        false
    }

    /// Jobs that are running now, for the status bar.
    pub fn running(&self) -> usize {
        0
    }
}

impl Render for Transfers {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
