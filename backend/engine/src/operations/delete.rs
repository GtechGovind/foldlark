//! Deletes, after every question that must be asked.

use std::path::Path;

use backend_core::{
    items::ItemPath,
    operations::{
        Step,
        danger::{DeleteRequest, check_delete},
        journal::OperationKind,
    },
};

use super::{
    DeleteQuestion, Question, Reply, look,
    work::{Unit, Worker},
};

impl Worker<'_> {
    pub fn delete(&mut self, items: Vec<ItemPath>, forever: bool, ask: bool) {
        let items = look::without_nested(items);
        if items.first().is_some_and(|first| self.operations.archives.is_inside(first)) {
            return self.delete_packed(&items, ask || forever);
        }
        if let Some(to_bin) = self.may_delete(&items, forever, ask)
            && self.begin(OperationKind::Delete)
        {
            self.delete_all(items, to_bin);
        }
    }

    /// Asks what must be asked. For each item whether it goes to the Recycle Bin, or `None` when it must stay.
    pub fn may_delete(&mut self, items: &[ItemPath], forever: bool, ask: bool) -> Option<Vec<bool>> {
        let example = items.first().cloned()?;
        let to_bin = self.can_recycle(items);
        let has_bin = !to_bin.contains(&false);
        let real = look::all_real(items);
        // The size is only shown when the files are gone for good, so only then all of it is counted.
        let most = if forever || !has_bin { u64::MAX } else { look::MANY };
        let count = look::count(items, most, &|| self.talk.stopped());
        let request = DeleteRequest { items: &real, count: count.items, has_bin, skip_bin: forever };
        let check = check_delete(request, &look::protected_places());
        if ask || check.permanent || !check.dangers.is_empty() {
            let question = DeleteQuestion {
                example,
                chosen: items.len(),
                count: count.items,
                bytes: count.bytes,
                counted_all: count.all,
                permanent: check.permanent,
                no_bin: !has_bin && !forever,
                dangers: check.dangers,
            };
            if self.ask(Question::Delete(question)) != Some(Reply::Yes) {
                return None;
            }
        }
        Some(to_bin.into_iter().map(|to_bin| to_bin && !forever).collect())
    }

    pub fn delete_all(&mut self, items: Vec<ItemPath>, to_bin: Vec<bool>) {
        let unit = |(path, to_bin): (ItemPath, bool)| {
            let step = if to_bin { Step::Recycle { path: path.clone() } } else { Step::Delete { path: path.clone() } };
            Unit { from: path, to: None, steps: vec![step] }
        };
        // Those that can come back go first, all in one batch.
        let (recycled, deleted): (Vec<_>, Vec<_>) = items.into_iter().zip(to_bin).partition(|(_, to_bin)| *to_bin);
        let units: Vec<Unit> = recycled.into_iter().chain(deleted).map(unit).collect();
        self.run_units(&units, &mut || {});
    }

    pub fn has_bin(&self, item: &Path) -> bool {
        (self.operations.has_bin)(item)
    }

    /// Whether each item can go to a Recycle Bin. Windows is asked once for each folder.
    fn can_recycle(&self, items: &[ItemPath]) -> Vec<bool> {
        let mut last: Option<(&Path, bool)> = None;
        items
            .iter()
            .map(|item| match (last, item.parent()) {
                (Some((known, has_bin)), Some(folder)) if known == folder => has_bin,
                (_, folder) => {
                    let has_bin = (self.operations.has_bin)(item);
                    last = folder.map(|folder| (folder, has_bin));
                    has_bin
                }
            })
            .collect()
    }
}
