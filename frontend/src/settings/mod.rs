//! The Settings page and the list of shortcuts. A change shows at once and is saved behind it.

mod help;

pub use help::show_help;

use gpui::{Context, IntoElement, Render, Styled, Window, div};

use crate::app::Run;

pub struct SettingsView {
    _run: Run,
}

impl SettingsView {
    pub fn new(run: Run, _: &mut Window, _: &mut Context<Self>) -> Self {
        Self { _run: run }
    }
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full()
    }
}
