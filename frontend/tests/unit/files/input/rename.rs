//! What the other tests look at.

use super::*;

impl FolderView {
    /// The box's text, its selected part and what is wrong with it.
    pub(in crate::files) fn rename_facts(&self, cx: &gpui::App) -> Option<(String, String, Option<String>)> {
        let renaming = self.renaming.as_ref()?;
        let input = renaming.input.read(cx);
        let problem = renaming.problem.as_ref().map(|problem| problem.text.clone());
        Some((input.value().to_string(), input.selected_value().to_string(), problem))
    }
}
