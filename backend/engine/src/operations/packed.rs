//! Takes things out of archives.
//!
//! Everything is first unpacked into a folder of our own beside the target. From there it goes to its place like
//! any other file, with the same questions, the same history and the same undo.

use std::path::Path;

use backend_core::{items::ItemPath, logs::events, operations::journal::OperationKind};
use backend_system::operations as system;
use plugin_api::{
    Progress,
    archives::{Done, Part, Question as Ask},
};

use super::{
    Failure, Layout, Question, Reply, look,
    transfer::{Mode, Transfers},
    work::Worker,
};
use crate::archives::{
    self, CANCELLED, NEEDS_PASSWORD, Password, Place, Staging, TOO_LARGE, WRONG_PASSWORD, contents, names,
};

type Pair = (ItemPath, ItemPath);
/// Entries that were left out, with the reason.
pub type LeftOut = Vec<(String, &'static str)>;

/// What of an archive is wanted.
struct Wanted {
    only: Option<Vec<String>>,
    /// The folder in the archive that all of it is in.
    inside: String,
    /// The folder of ours that gets it.
    to: ItemPath,
}

impl Worker<'_> {
    pub fn extract(&mut self, archives: &[ItemPath], to: &Path, layout: Layout) {
        if !self.begin(OperationKind::Extract) {
            return;
        }
        let mut transfers = Transfers::new(Mode::Unpack);
        for archive in archives {
            if self.talk.stopped() {
                return;
            }
            if let Err(code) = self.extract_one(archive, to, layout, &mut transfers) {
                self.give_up(archive, None, code);
            }
        }
    }

    fn extract_one(
        &mut self,
        archive: &Path,
        to: &Path,
        layout: Layout,
        transfers: &mut Transfers,
    ) -> Result<(), &'static str> {
        let place = self.operations.archives.locate(archive, true, &|| self.talk.stopped())?;
        let staging = self.operations.archives.staging(to)?;
        let name = archives::stem(archive);
        let whole = staging.folder.join(&name);
        let wanted = Wanted { only: None, inside: place.inside.clone(), to: whole.clone() };
        let left_out = self.unpack(&place, &staging, &wanted)?;
        let inside = look::children(&whole).map_err(|reason| reason.code())?;
        let is_whole = match layout {
            Layout::Here => false,
            Layout::Folder => true,
            Layout::Smart => inside.len() != 1,
        };
        let folder = if is_whole { to.join(&name) } else { to.to_owned() };
        let pairs = if is_whole {
            vec![(whole.clone(), folder.clone())]
        } else {
            inside.into_iter().map(|item| (whole.join(&item), to.join(item))).collect()
        };
        self.place(transfers, &whole, &place, pairs);
        self.tell_left_out(&place, &folder, left_out);
        Ok(())
    }

    /// Copies items out of archives, each to its new full path.
    pub fn take_out(&mut self, items: Vec<Pair>) {
        if !self.begin(OperationKind::Extract) {
            return;
        }
        // Those that lie together go together, because the plugin reads the whole archive each time.
        let mut groups: Vec<((ItemPath, ItemPath), Vec<Pair>)> = Vec::new();
        for (from, to) in items {
            let folders = (from.parent().unwrap_or(&from).to_owned(), to.parent().unwrap_or(&to).to_owned());
            match groups.iter_mut().find(|(known, _)| *known == folders) {
                Some((_, group)) => group.push((from, to)),
                None => groups.push((folders, vec![(from, to)])),
            }
        }
        let mut transfers = Transfers::new(Mode::Unpack);
        for ((from, to), items) in groups {
            if self.talk.stopped() {
                return;
            }
            if let Err(code) = self.take_out_group(&from, &to, &items, &mut transfers) {
                for (item, to) in &items {
                    self.give_up(item, Some(to), code);
                }
            }
        }
    }

    fn take_out_group(
        &mut self,
        from: &Path,
        to: &Path,
        items: &[Pair],
        transfers: &mut Transfers,
    ) -> Result<(), &'static str> {
        let place = self.operations.archives.locate(from, true, &|| self.talk.stopped())?;
        let staging = self.operations.archives.staging(to)?;
        let own = |path: &Path| path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let only = items.iter().map(|(from, _)| contents::inside(&place.inside, &own(from))).collect();
        let wanted = Wanted { only: Some(only), inside: place.inside.clone(), to: staging.folder.clone() };
        let left_out = self.unpack(&place, &staging, &wanted)?;
        let mut pairs = Vec::new();
        for (from, to) in items {
            let unpacked = staging.folder.join(own(from));
            if matches!(look::look(&unpacked), Ok(Some(_))) {
                pairs.push((unpacked, to.clone()));
            } else if !left_out.iter().any(|(name, _)| contents::split(name).1 == own(from)) {
                self.fail(from, Some(to), "not_found");
            }
        }
        self.place(transfers, &staging.folder, &place, pairs);
        self.tell_left_out(&place, to, left_out);
        Ok(())
    }

    /// Takes items of an archive out, so that they can go into another one. Returns where they are.
    pub fn unpack_for_adding(&mut self, items: &[ItemPath], staging: &Staging) -> Result<Vec<ItemPath>, &'static str> {
        let folder = items[0].parent().ok_or("bad_name")?;
        let place = self.operations.archives.locate(folder, true, &|| self.talk.stopped())?;
        let own: Vec<_> = items.iter().filter_map(|item| Some(item.file_name()?.to_string_lossy())).collect();
        let only = own.iter().map(|name| contents::inside(&place.inside, name)).collect();
        let wanted = Wanted { only: Some(only), inside: place.inside.clone(), to: staging.folder.clone() };
        // All or nothing: what is missing here would silently be missing there.
        match self.unpack(&place, staging, &wanted)?.first() {
            Some((_, code)) => Err(code),
            None => Ok(own.iter().map(|name| staging.folder.join(&**name)).collect()),
        }
    }

    /// Brings unpacked items to their place. `unpacked` is the folder in the archive that `place` names.
    fn place(&mut self, transfers: &mut Transfers, unpacked: &Path, place: &Place, pairs: Vec<Pair>) {
        self.unpacked = Some((unpacked.into(), names::join(&place.shown, &place.inside)));
        transfers.run(self, pairs);
        self.unpacked = None;
    }

    /// A path in the folder where an archive was unpacked means nothing to the user. This is where it came from.
    pub fn known_as(&self, path: &Path) -> ItemPath {
        let known = self.unpacked.as_ref().and_then(|(folder, archive)| {
            let rest = path.strip_prefix(folder).ok()?;
            Some(if rest.as_os_str().is_empty() { archive.clone() } else { archive.join(rest) })
        });
        known.unwrap_or_else(|| path.to_owned())
    }

    fn unpack(&mut self, place: &Place, staging: &Staging, wanted: &Wanted) -> Result<LeftOut, &'static str> {
        let question = |password, allow_large| Ask::Unpack {
            archive: place.file.clone(),
            only: wanted.only.clone(),
            inside: wanted.inside.clone(),
            to: wanted.to.clone(),
            password,
            allow_large,
        };
        let make_folder =
            || std::fs::create_dir_all(&wanted.to).map_err(|error| system::OperationError::from(error).code());
        make_folder()?;
        let again = || staging.clear().and_then(|()| make_folder());
        self.ask_plugin(events::ARCHIVE_EXTRACT, place, &question, &again).map(|(_, left_out)| left_out)
    }

    /// Asks the plugin, and the user when it needs a password or a yes. `again` runs before each new try.
    pub fn ask_plugin(
        &mut self,
        event: &'static str,
        place: &Place,
        question: &dyn Fn(Option<Password>, bool) -> Ask,
        again: &dyn Fn() -> Result<(), &'static str>,
    ) -> Result<(Done, LeftOut), &'static str> {
        let archives = &self.operations.archives;
        let mut allow_large = false;
        loop {
            let (mut left_out, mut last) = (Vec::new(), system::Progress::default());
            let hold = self.hold(false);
            let result = archives.logged(event, |archives| {
                let question = question(archives.password(&place.file), allow_large);
                archives.call(&question, &|| hold.wish(), &mut |part| match part {
                    Part::Progress(now) => last = self.tell_progress(now),
                    Part::LeftOut { name, code } => left_out.push((name, names::known_code(&code))),
                    Part::Entries(_) => {}
                })
            });
            drop(hold);
            match result {
                Ok(done) => {
                    self.talk.batch_ended(&last);
                    return Ok((done, left_out));
                }
                Err(code) => self.clear_the_way(place, code, &mut allow_large)?,
            }
            again()?;
        }
    }

    /// Asks for what the plugin needs to try once more. An error when there is nothing to ask, or no answer.
    pub fn clear_the_way(
        &mut self,
        place: &Place,
        code: &'static str,
        allow_large: &mut bool,
    ) -> Result<(), &'static str> {
        let archive = place.shown.clone();
        match code {
            NEEDS_PASSWORD | WRONG_PASSWORD => {
                self.operations.archives.set_password(&place.file, None);
                match self.ask(Question::Password { archive, wrong: code == WRONG_PASSWORD }) {
                    Some(Reply::Password(password)) => {
                        self.operations.archives.set_password(&place.file, Some(password));
                        Ok(())
                    }
                    _ => Err(CANCELLED),
                }
            }
            TOO_LARGE if !*allow_large => match self.ask(Question::LargeArchive { archive }) {
                Some(Reply::Yes) => {
                    *allow_large = true;
                    Ok(())
                }
                _ => Err(CANCELLED),
            },
            code => Err(code),
        }
    }

    pub fn tell_progress(&self, now: Progress) -> system::Progress {
        let now = system::Progress {
            items_done: now.items_done,
            items_total: now.items_total,
            bytes_done: now.bytes_done,
            bytes_total: now.bytes_total,
            failures: Vec::new(),
        };
        self.talk.progress(&now);
        now
    }

    /// `path` did not work at all. When the user did not want to answer, it counts as skipped.
    pub fn give_up(&mut self, path: &Path, to: Option<&Path>, code: &'static str) {
        if code == CANCELLED {
            self.summary.skipped += usize::from(!self.talk.cancelled());
        } else {
            self.fail(path, to, code);
        }
    }

    /// Tells which entries are missing in `to`.
    fn tell_left_out(&mut self, place: &Place, to: &Path, left_out: LeftOut) {
        self.summary.failed += left_out.len();
        let failure = |(name, code): (String, &'static str)| {
            let below = name.strip_prefix(place.inside.as_str()).map_or("", |rest| rest.trim_start_matches('/'));
            // Only a clean name is a place where it could still go.
            let is_clean = !below.is_empty() && below.split('/').all(names::is_clean);
            Failure { path: names::join(&place.shown, &name), to: is_clean.then(|| names::join(to, below)), code }
        };
        self.talk.failed(left_out.into_iter().map(failure).collect());
    }
}
