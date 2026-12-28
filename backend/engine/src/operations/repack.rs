//! Makes archives, and changes what is in them.
//!
//! The new archive is always written next to its place first. Only when it is complete does it take the name, and
//! the old one goes to the Recycle Bin. So nothing that fails halfway touches the old archive.

use std::path::Path;

use backend_core::{
    items::{ItemKind, ItemPath},
    logs::events,
    operations::{Step, journal::OperationKind, names::check_name, names::keep_both_name},
};
use backend_system::drives::space;
use plugin_api::archives::{Added, Changes, How, Part, Question as Ask, Source};

use super::{
    DeleteQuestion, Failure, Question, Reply,
    check::{Trouble, unreadable_in},
    look,
    packed::LeftOut,
    transfer::{Mode, Transfers},
    work::{Unit, Worker},
};
use crate::archives::{Contents, Place, READ_ONLY, contents, names};

impl Worker<'_> {
    pub fn pack(&mut self, items: Vec<ItemPath>, to: &Path, how: How) {
        let items = look::without_nested(items);
        if self.begin(OperationKind::Pack)
            && let Err(code) = self.pack_items(&items, to, how)
        {
            self.give_up(to, None, code);
        }
    }

    fn pack_items(&mut self, items: &[ItemPath], to: &Path, how: How) -> Result<(), &'static str> {
        let (Some(folder), Some(name)) = (to.parent(), to.file_name()) else { return Err("bad_name") };
        if !self.accepts(Trouble { room: None, items: unreadable_in(items, self.talk) }) {
            return Ok(());
        }
        let archives = &self.operations.archives;
        let staging = archives.staging(folder)?;
        let own = |item: &ItemPath| item.file_name().map(|name| name.to_string_lossy().into_owned());
        let added = items.iter().filter_map(|item| Some(Added { from: Source::Disk(item.clone()), to: own(item)? }));
        let added: Vec<_> = added.collect();
        let question = Ask::Pack { items: added.clone(), to: staging.folder.join(name), how };
        let (mut left_out, mut last) = (LeftOut::new(), Default::default());
        let hold = self.hold(false);
        archives.logged(events::ARCHIVE_CREATE, |archives| {
            archives.call(&question, &|| hold.wish(), &mut |part| match part {
                Part::Progress(now) => last = self.tell_progress(now),
                Part::LeftOut { name, code } => left_out.push((name, names::known_code(&code))),
                Part::Entries(_) => {}
            })
        })?;
        drop(hold);
        self.talk.batch_ended(&last);

        let made = look::children(&staging.folder).map_err(|reason| reason.code())?;
        // One part alone is the whole archive, and then needs no number.
        let is_one = made.len() == 1;
        let target = |part: &ItemPath| if is_one { to.to_owned() } else { folder.join(part) };
        let pairs: Vec<_> = made.iter().map(|part| (staging.folder.join(part), target(part))).collect();
        let first = pairs.first().map(|(_, to)| to.clone());
        self.unpacked = Some((staging.folder.clone(), folder.into()));
        Transfers::new(Mode::Unpack).run(self, pairs);
        self.unpacked = None;
        // With another name, or skipped, there is nothing to select.
        self.summary.made = first.filter(|_| self.summary.done == made.len());
        self.tell_not_added(&added, &left_out);
        Ok(())
    }

    /// Tells which files are not in the archive, by where they are on the disk.
    pub fn tell_not_added(&mut self, added: &[Added], left_out: &LeftOut) {
        self.summary.failed += left_out.len();
        let failure = |(name, code): &(String, &'static str)| {
            let path = added.iter().find_map(|added| match &added.from {
                Source::Disk(path) => {
                    let rest = name.strip_prefix(added.to.as_str())?;
                    (rest.is_empty() || rest.starts_with('/')).then(|| names::join(path, rest.trim_start_matches('/')))
                }
                _ => None,
            });
            Failure { path: path.unwrap_or_else(|| name.into()), to: None, code }
        };
        self.talk.failed(left_out.iter().map(failure).collect());
    }

    /// The archive that `folder` is in, when it can be changed.
    pub fn changeable(&mut self, folder: &Path) -> Result<(Place, std::sync::Arc<Contents>), &'static str> {
        let stopped = || self.talk.stopped();
        let place = self.operations.archives.locate(folder, true, &stopped)?;
        let contents = self.operations.archives.contents(&place.file, &stopped)?;
        if place.is_nested() || !contents.can_change { Err(READ_ONLY) } else { Ok((place, contents)) }
    }

    /// Writes the changed archive and puts it in place of the old one. Returns the files that could not be added.
    pub fn change(&mut self, place: &Place, changes: &Changes) -> Result<LeftOut, &'static str> {
        let (Some(folder), Some(name)) = (place.file.parent(), place.file.file_name()) else { return Err("bad_name") };
        let size = look::look(&place.file).ok().flatten().map_or(0, |archive| archive.size);
        if space(folder).is_ok_and(|space| space.free < size) {
            return Err("disk_full");
        }
        let before = look::look(&place.file);
        let staging = self.operations.archives.staging(folder)?;
        let new = staging.folder.join(name);
        let question = |password, _| Ask::Change {
            archive: place.file.clone(),
            to: new.clone(),
            changes: changes.clone(),
            password,
        };
        let (_, left_out) = self.ask_plugin(events::ARCHIVE_CHANGE, place, &question, &|| staging.clear())?;
        if self.talk.stopped() {
            return Err(crate::archives::CANCELLED);
        }
        // Another program may have saved it meanwhile. That work must not be lost.
        if look::look(&place.file) != before {
            return Err("changed");
        }
        if !self.begin(OperationKind::ChangeArchive) {
            return Ok(left_out);
        }
        let old = place.file.clone();
        let taken = |name: &str| !matches!(look::look(&old.with_file_name(name)), Ok(None));
        let free = old.with_file_name(keep_both_name(&name.to_string_lossy(), ItemKind::File, &taken));
        let steps = if (self.operations.has_bin)(&old) {
            vec![
                Step::Unpack { from: new.clone(), to: free.clone() },
                Step::Recycle { path: old.clone() },
                Step::Rename { from: free, to: old.clone() },
            ]
        } else {
            vec![Step::Move { from: new.clone(), to: old.clone(), replace: true }]
        };
        self.unpacked = Some((new.clone(), old.clone()));
        self.run_units(&[Unit { from: new, to: Some(old), steps }], &mut || {});
        self.unpacked = None;
        Ok(left_out)
    }

    pub fn rename_packed(&mut self, item: &Path, name: &str) {
        if let Err(code) = self.try_rename_packed(item, name) {
            self.give_up(item, None, code);
        }
    }

    fn try_rename_packed(&mut self, item: &Path, name: &str) -> Result<(), &'static str> {
        check_name(name).map_err(|error| error.code())?;
        let (place, contents) = self.changeable(item.parent().unwrap_or(item))?;
        let old = item.file_name().unwrap_or_default().to_string_lossy();
        if old == name {
            return Ok(());
        }
        let is_only_case = old.to_lowercase() == name.to_lowercase();
        let (from, to) = (contents::inside(&place.inside, &old), contents::inside(&place.inside, name));
        if contents.item(&from).is_none() {
            return Err("not_found");
        }
        if contents.item(&to).is_some() && !is_only_case {
            return Err("name_taken");
        }
        self.change(&place, &Changes { rename: vec![(from, to)], ..Changes::default() }).map(drop)
    }

    /// Makes a new item in an archive, with the content of `from`.
    pub fn make_packed(&mut self, inside: &Path, name: &str, kind: ItemKind, from: Source) {
        let made = self.changeable(inside).and_then(|(place, contents)| {
            check_name(name).map_err(|error| error.code())?;
            let taken = |name: &str| contents.item(&contents::inside(&place.inside, name)).is_some();
            let name = if taken(name) { keep_both_name(name, kind, &taken) } else { name.to_owned() };
            let add = vec![Added { from, to: contents::inside(&place.inside, &name) }];
            self.change(&place, &Changes { add, ..Changes::default() })?;
            Ok(inside.join(name))
        });
        match made {
            Ok(path) => self.summary.made = (self.summary.done == 1).then_some(path),
            Err(code) => self.give_up(inside, None, code),
        }
    }

    /// Deletes items of an archive. The old archive goes to the Recycle Bin, so it can be undone.
    pub fn delete_packed(&mut self, items: &[ItemPath], ask: bool) {
        let Some(folder) = items.first().and_then(|item| item.parent()) else { return };
        if let Err(code) = self.try_delete_packed(folder, items, ask) {
            self.give_up(&items[0], None, code);
        }
    }

    fn try_delete_packed(&mut self, folder: &Path, items: &[ItemPath], ask: bool) -> Result<(), &'static str> {
        let (place, contents) = self.changeable(folder)?;
        let own = |item: &ItemPath| item.file_name().map(|name| name.to_string_lossy().into_owned());
        let remove: Vec<String> =
            items.iter().filter_map(|item| Some(contents::inside(&place.inside, &own(item)?))).collect();
        let has_bin = (self.operations.has_bin)(&place.file);
        if ask || !has_bin {
            let (mut count, mut bytes) = (0, 0);
            for name in &remove {
                let amount = contents.amount(name);
                let is_folder = !contents.is_file(name);
                count += amount.files + amount.folders + u64::from(is_folder);
                bytes += amount.bytes;
            }
            let question = DeleteQuestion {
                example: items[0].clone(),
                chosen: items.len(),
                count,
                bytes,
                counted_all: true,
                permanent: !has_bin,
                no_bin: !has_bin,
                dangers: Vec::new(),
            };
            if self.ask(Question::Delete(question)) != Some(Reply::Yes) {
                return Ok(());
            }
        }
        self.change(&place, &Changes { remove, ..Changes::default() }).map(drop)
    }
}
