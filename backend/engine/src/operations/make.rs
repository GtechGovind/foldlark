//! Makes something new: links, a folder around chosen items, and files from what was copied in another app.

use std::{
    collections::{BTreeSet, HashSet},
    fs, io,
    path::Path,
    process,
    sync::atomic::{AtomicU32, Ordering},
};

use backend_core::{
    items::{ItemKind, ItemPath},
    navigation::is_remote,
    operations::{LinkKind, Step, journal::OperationKind, names::keep_both_name},
};
use backend_system::{
    operations::{self as system, OperationError, Outcome, Refused},
    shell::{Template, TemplateContent},
};
use plugin_api::archives::Source;

use super::{
    Operations, look,
    work::{Unit, Worker},
};
use crate::Running;

/// Windows wants this ending, and never shows it.
const SHORTCUT: &str = ".lnk";

impl Operations {
    /// Says for each kind of link to `items` whether it can be made in `folder`, or a code for why not.
    pub fn link_kinds(&self, items: Vec<ItemPath>, folder: ItemPath) -> io::Result<Running<[(LinkKind, Refused); 4]>> {
        let probe = self.shared.data.clone();
        Running::start("link kinds", move |events, _| {
            events.send(system::link_kinds(&items, &folder, &probe));
        })
    }
}

impl Worker<'_> {
    /// Makes an empty item called `name`, or with a number when that is taken.
    pub fn make_new(&mut self, inside: &Path, name: &str, kind: ItemKind) {
        if self.operations.archives.split(inside).is_some() {
            let empty = if kind == ItemKind::Folder { Source::EmptyFolder } else { Source::EmptyFile };
            return self.make_packed(inside, name, kind, empty);
        }
        self.make(inside, name, kind, |path| Step::New { path, kind });
    }

    pub fn make_from(&mut self, inside: &Path, name: &str, template: Template) {
        let name = format!("{name}{}", template.ending);
        match template.content {
            TemplateContent::Nothing => self.make_new(inside, &name, ItemKind::File),
            TemplateContent::CopyOf(file) => self.make_copy(inside, &name, file),
            TemplateContent::Bytes(bytes) => self.make_with(inside, &name, &bytes),
        }
    }

    /// Makes an item called `name`, or with a number when that is taken.
    fn make(&mut self, inside: &Path, name: &str, kind: ItemKind, step: impl FnOnce(ItemPath) -> Step) {
        let path = inside.join(free_name(name, kind, inside, &HashSet::new()));
        if self.begin(OperationKind::New) && self.make_at(&path, step(path.clone())) {
            self.summary.made = Some(path);
        }
    }

    fn make_at(&mut self, path: &Path, step: Step) -> bool {
        self.run_units(&[Unit { from: path.to_owned(), to: None, steps: vec![step] }], &mut || {})
            && self.summary.done == 1
    }

    fn make_copy(&mut self, inside: &Path, name: &str, file: ItemPath) {
        if self.operations.archives.split(inside).is_some() {
            return self.make_packed(inside, name, ItemKind::File, Source::Disk(file));
        }
        self.make(inside, name, ItemKind::File, |to| Step::Copy { from: file, to, replace: false });
    }

    /// From a file of ours it is copied like any other, also to a server or into an archive.
    fn make_with(&mut self, inside: &Path, name: &str, content: &[u8]) {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let folder = self.operations.shared.data.join("templates");
        let file = folder.join(format!("{}-{}", process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        match fs::create_dir_all(&folder).and_then(|()| fs::write(&file, content)) {
            Ok(()) => self.make_copy(inside, name, file.clone()),
            Err(error) => self.refuse(OperationError::from(error).code()),
        }
        // When it stays, the next start with this number writes over it.
        let _ = fs::remove_file(file);
    }

    /// Makes a file with this content.
    pub fn save(&mut self, inside: &Path, name: &str, content: &[u8]) {
        if is_remote(inside) || self.operations.archives.split(inside).is_some() {
            return self.make_with(inside, name, content);
        }
        let path = inside.join(free_name(name, ItemKind::File, inside, &HashSet::new()));
        let step = Step::New { path: path.clone(), kind: ItemKind::File };
        if !self.begin(OperationKind::New) {
            return;
        }
        let Some(ids) = self.plan(std::slice::from_ref(&step)) else { return };
        let outcome = match system::save(&path, content) {
            Ok(place) => Outcome { now_at: Some(place), failed: None },
            Err(reason) => Outcome { now_at: None, failed: Some(reason) },
        };
        let made = outcome.now_at.clone();
        let mut not_done = Vec::new();
        match self.settle_step(ids[0], &step, outcome, true, &mut not_done) {
            Ok(()) => (self.summary.done, self.summary.made) = (1, made),
            Err(code) => self.fail(&path, None, code),
        }
        self.forget(&not_done);
    }

    /// Makes a link in `folder` for each item. A taken name gets a number.
    pub fn link(&mut self, items: Vec<ItemPath>, folder: &Path, kind: LinkKind) {
        if is_remote(folder) || self.operations.archives.split(folder).is_some() || self.are_elsewhere(&items) {
            return self.refuse(OperationError::NotSupported.code());
        }
        if !self.begin(OperationKind::Link) {
            return;
        }
        let mut given = HashSet::new();
        let units = items.into_iter().map(|from| {
            // A whole drive has only its letter.
            let letter = || from.to_string_lossy().chars().filter(|letter| letter.is_alphanumeric()).collect();
            let name = from.file_name().map_or_else(letter, |name| name.to_string_lossy().into_owned());
            let is_folder = matches!(look::look(&from), Ok(Some(now)) if now.kind == ItemKind::Folder);
            let (name, of) = match kind {
                LinkKind::Shortcut => (name + SHORTCUT, ItemKind::File),
                _ => (name, if is_folder { ItemKind::Folder } else { ItemKind::File }),
            };
            let name = free_name(&name, of, folder, &given);
            given.insert(name.to_lowercase());
            let to = folder.join(name);
            let steps = vec![Step::Link { from: from.clone(), to: to.clone(), kind }];
            Unit { from, to: Some(to), steps }
        });
        let units: Vec<_> = units.collect();
        self.note_new_in(folder, |this| _ = this.run_units(&units, &mut || {}));
    }

    /// Puts `items`, which lie beside each other, into a new folder there. All of it is one entry of the history.
    pub fn gather(&mut self, items: Vec<ItemPath>, name: &str) {
        let Some(inside) = items.first().and_then(|item| item.parent()).map(Path::to_owned) else { return };
        if self.are_elsewhere(&items) {
            return self.refuse(OperationError::NotSupported.code());
        }
        let folder = inside.join(free_name(name, ItemKind::Folder, &inside, &HashSet::new()));
        if !self.begin(OperationKind::Gather)
            || !self.make_at(&folder, Step::New { path: folder.clone(), kind: ItemKind::Folder })
        {
            return;
        }
        // The folder is not one of the items.
        self.summary.done = 0;
        let unit = |from: ItemPath| {
            let to = folder.join(from.file_name()?);
            let steps = vec![Step::Move { from: from.clone(), to: to.clone(), replace: false }];
            Some(Unit { from, to: Some(to), steps })
        };
        let units: Vec<_> = look::without_nested(items).into_iter().filter_map(unit).collect();
        self.run_units(&units, &mut || {});
        self.summary.made = Some(folder);
    }

    /// Whether one of them is on a server or in an archive, where Windows cannot do anything.
    fn are_elsewhere(&self, items: &[ItemPath]) -> bool {
        items.iter().any(|item| is_remote(item) || self.operations.archives.is_inside(item))
    }

    /// Does `work` and tells the user what is new in `folder`.
    pub fn note_new_in(&mut self, folder: &Path, work: impl FnOnce(&mut Self)) {
        self.placed = Some((folder.to_owned(), BTreeSet::new()));
        work(self);
        self.summary.placed = self.placed.take().into_iter().flat_map(|(_, placed)| placed).collect();
    }
}

/// `name`, or with a number when it is taken in `folder` or among `given`, which has small letters only.
fn free_name(name: &str, kind: ItemKind, folder: &Path, given: &HashSet<String>) -> String {
    let taken =
        |name: &str| given.contains(&name.to_lowercase()) || !matches!(look::look(&folder.join(name)), Ok(None));
    if taken(name) { keep_both_name(name, kind, &taken) } else { name.to_owned() }
}

#[cfg(test)]
#[path = "../../tests/unit/operations/make.rs"]
mod tests;
