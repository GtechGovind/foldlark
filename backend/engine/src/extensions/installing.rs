//! Installs add-ons from a zip file, and removes them.
//!
//! Everything is checked in a folder of our own before the user is asked. Only after a yes does it move to its
//! place, so nothing of it can start before.

use std::{
    cell::Cell,
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use backend_core::settings::{MANIFEST, Manifest, Want};
use plugin_api::{
    Wish,
    archives::{Part, Question},
};

use crate::{Cancel, Running, archives::Contents};

use super::{Extensions, code};

/// An add-on is one program with a few texts.
const MOST_FILES: u64 = 100;
const MOST_FOLDERS: u64 = 20;
const MOST_BYTES: u64 = 64 << 20;
const LARGEST_MANIFEST: u64 = 64 << 10;
/// How a program for Windows begins.
const PROGRAM: &[u8] = b"MZ";
/// A program that has just ended may hold its file for a moment.
const TRIES: u32 = 20;
const BETWEEN: Duration = Duration::from_millis(50);

/// An add-on that was checked and can be installed. Dropping it throws it away.
#[derive(Debug)]
pub struct Offer {
    pub manifest: Manifest,
    /// What is installed under the same id.
    pub old: Option<Manifest>,
    folder: PathBuf,
}

impl Offer {
    /// What the user must agree to. For an update only what the old version did not want.
    pub fn new_wants(&self) -> Vec<Want> {
        self.manifest.new_wants(self.old.as_ref())
    }

    /// Whether the user must be asked. Choosing the file is enough for an update that wants nothing more.
    pub fn must_ask(&self) -> bool {
        self.old.is_none() || !self.new_wants().is_empty()
    }
}

impl Drop for Offer {
    fn drop(&mut self) {
        // After installing it is no longer there. What cannot be removed now goes the next day.
        let _ = fs::remove_dir_all(&self.folder);
    }
}

impl Extensions {
    /// Checks the add-on in a zip file. Sends it, or a short fixed reason why it cannot be installed.
    pub fn look_into(&self, zip: PathBuf) -> io::Result<Running<Result<Offer, &'static str>>> {
        let this = self.clone();
        Running::start("add-on check", move |events, cancel| {
            events.send(this.offer(&zip, cancel));
        })
    }

    fn offer(&self, zip: &Path, cancel: &Cancel) -> Result<Offer, &'static str> {
        if !zip.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("zip")) {
            return Err("addon_none");
        }
        let stopped = || cancel.is_stopped();
        // Names, sizes and count, before anything is unpacked.
        check_contents(&*self.0.archives.contents(zip, &stopped)?)?;
        // From here on dropping it removes what was unpacked.
        let mut offer = Offer { manifest: Manifest::default(), old: None, folder: self.work_folder()? };
        self.unpack(zip, &offer.folder, cancel)?;
        // The sizes in a zip are only a claim, and the file may have changed in between.
        check_folder(&offer.folder)?;
        offer.manifest = Manifest::read(&fs::read(offer.folder.join(MANIFEST)).map_err(code)?)?;
        let program = fs::read(offer.folder.join(&offer.manifest.program)).map_err(|_| "addon_no_program")?;
        if !program.starts_with(PROGRAM) {
            return Err("addon_no_program");
        }
        let id = &offer.manifest.id;
        offer.old = self.0.settings.read(|settings| {
            settings.extensions.iter().find(|old| old.manifest.id == *id).map(|old| old.manifest.clone())
        });
        Ok(offer)
    }

    fn unpack(&self, zip: &Path, to: &Path, cancel: &Cancel) -> Result<(), &'static str> {
        let question = Question::Unpack {
            archive: zip.into(),
            only: None,
            inside: String::new(),
            to: to.into(),
            password: None,
            allow_large: false,
        };
        let (is_too_large, left_out) = (Cell::new(false), Cell::new(false));
        let stopped = || Wish::stop_if(cancel.is_stopped() || is_too_large.get());
        let done = self.0.archives.call(&question, &stopped, &mut |part| match part {
            Part::Progress(now) => is_too_large.set(is_too_large.get() || now.bytes_done > MOST_BYTES),
            Part::LeftOut { .. } => left_out.set(true),
            Part::Entries(_) => {}
        });
        match done {
            _ if is_too_large.get() => Err("addon_too_large"),
            Ok(_) if left_out.get() => Err("addon_unsafe"),
            done => done.map(drop),
        }
    }

    /// Puts it in its place, after the user said yes. An older version goes. Sends an error code when it failed.
    ///
    /// Dropping the job does not stop it.
    pub fn install(&self, offer: Offer) -> io::Result<Running<Result<(), &'static str>>> {
        let this = self.clone();
        Running::start("add-on install", move |events, _| {
            events.send(this.put(&offer));
        })
    }

    fn put(&self, offer: &Offer) -> Result<(), &'static str> {
        let place = self.folder_of(&offer.manifest);
        self.stop(&offer.manifest.id);
        // The same version once more, or what a crash left behind.
        remove(&place).map_err(code)?;
        fs::create_dir_all(place.parent().ok_or("not_found")?).map_err(code)?;
        again(|| fs::rename(&offer.folder, &place)).map_err(code)?;
        let saved = self.0.settings.change(|settings| settings.add_extension(offer.manifest.clone()));
        self.clean_up();
        saved.map_err(|error| error.code())
    }

    /// Ends it and deletes its folder. Sends an error code when some of it is still there.
    ///
    /// Dropping the job does not stop it.
    pub fn remove(&self, id: String) -> io::Result<Running<Result<(), &'static str>>> {
        let this = self.clone();
        Running::start("add-on remove", move |events, _| {
            // First from the list, so that nothing starts it again.
            let saved = this.0.settings.change(|settings| settings.remove_extension(&id));
            this.stop(&id);
            this.clean_up();
            events.send(saved.map_err(|error| error.code()));
        })
    }

    /// Deletes the folders of versions that are not installed. One that is in use goes the next time.
    fn clean_up(&self) {
        let installed: Vec<PathBuf> = self.0.settings.read(|settings| {
            let good = settings.extensions.iter().filter(|extension| extension.manifest.check().is_ok());
            good.map(|extension| self.folder_of(&extension.manifest)).collect()
        });
        let work = self.work();
        for add_on in folders(&self.0.folder).filter(|add_on| *add_on != work) {
            for version in folders(&add_on).filter(|version| !installed.contains(version)) {
                let _ = remove(&version);
            }
            // Only works when nothing is in it any more.
            let _ = fs::remove_dir(add_on);
        }
    }
}

fn check_contents(contents: &Contents) -> Result<(), &'static str> {
    let amount = contents.amount("");
    if !contents.problems.is_empty() || contents.is_locked {
        return Err("addon_unsafe");
    }
    if amount.files > MOST_FILES || amount.folders > MOST_FOLDERS || amount.bytes > MOST_BYTES {
        return Err("addon_too_large");
    }
    let manifest = contents.item(MANIFEST).filter(|_| contents.is_file(MANIFEST)).ok_or("addon_none")?;
    if manifest.size > LARGEST_MANIFEST { Err("addon_too_large") } else { Ok(()) }
}

/// Looks at what was really unpacked: only files and folders, and not too much.
fn check_folder(folder: &Path) -> Result<(), &'static str> {
    let (mut waiting, mut files, mut folders, mut bytes) = (vec![folder.to_path_buf()], 0, 0, 0);
    while let Some(folder) = waiting.pop() {
        for entry in fs::read_dir(folder).map_err(code)? {
            let entry = entry.map_err(code)?;
            let data = entry.metadata().map_err(code)?;
            if data.is_dir() {
                folders += 1;
                waiting.push(entry.path());
            } else if data.is_file() {
                files += 1;
                bytes += data.len();
            } else {
                return Err("addon_unsafe");
            }
            if files > MOST_FILES || folders > MOST_FOLDERS || bytes > MOST_BYTES {
                return Err("addon_too_large");
            }
        }
    }
    let manifest = fs::metadata(folder.join(MANIFEST)).map_err(|_| "addon_none")?;
    if manifest.len() > LARGEST_MANIFEST { Err("addon_too_large") } else { Ok(()) }
}

fn folders(inside: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    let entries = fs::read_dir(inside).into_iter().flatten().flatten();
    entries.filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir())).map(|entry| entry.path())
}

/// Deletes a folder with all in it. One that is not there is fine.
fn remove(folder: &Path) -> io::Result<()> {
    again(|| match fs::remove_dir_all(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        done => done,
    })
}

fn again(work: impl Fn() -> io::Result<()>) -> io::Result<()> {
    for _ in 1..TRIES {
        if work().is_ok() {
            return Ok(());
        }
        thread::sleep(BETWEEN);
    }
    work()
}
