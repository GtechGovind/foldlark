use super::*;

impl FolderView {
    /// Each column with the number of its items.
    pub(in crate::files) fn shown_parents(&self) -> Vec<(ItemPath, usize)> {
        self.parents.columns.iter().map(|column| (column.folder.clone(), column.rows.visible.len())).collect()
    }
}
