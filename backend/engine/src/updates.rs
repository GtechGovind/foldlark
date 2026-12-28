//! Looks for a newer version, fetches it and starts its setup, only when the user wants that.
//!
//! The plugin `updater` talks to the internet. What it brings counts only when the owner of the app signed it, and
//! that is checked here, once more right before the setup starts. Whatever goes wrong, the program that runs now is
//! not touched before that.

use std::{
    fs::{self, File},
    io,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, SystemTime},
};

use backend_core::logs::{Job, events};
pub use backend_system::security::update::UpdateKey;
use backend_system::{
    security::update::{SignedUpdate, Version, signed_name},
    shell::program,
};
use plugin_api::{
    Plugin, PluginError,
    updates::{UpdateAnswer, UpdateQuestion},
};

use crate::{Cancel, Events, Running, Shared, operations::Operations};

/// Longer than each step of Windows may take, so that its own reason arrives.
const SILENCE: Duration = Duration::from_secs(50);
/// With the switch on, the app looks once a day.
const LOOK_AGAIN: Duration = Duration::from_secs(24 * 60 * 60);
/// Others may read the setup while it is checked and started, but not change it.
const SHARE_READ: u32 = 1;

const PAGE: &str = "https://github.com/GtechGovind/foldlark/releases/tag/v";
/// How the newest version was described the last time we looked.
const NEWEST: &str = "newest.txt";
/// The version whose setup we started. It is gone again once that version runs.
const STARTED: &str = "started.txt";

/// Everything about updates of the app itself.
#[derive(Clone)]
pub struct Updates(Arc<Inner>);

struct Inner {
    /// Holds only what this file puts there.
    folder: PathBuf,
    plugin: Plugin,
    /// Without a key nothing could be checked, so nothing is ever looked for.
    key: Option<UpdateKey>,
    own: Option<Version>,
    can_replace: fn() -> bool,
    /// One download or look at a time.
    work: Mutex<()>,
}

/// A newer version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Update {
    /// Such as "0.2.0".
    pub version: String,
    pub bytes: u64,
    /// Where to read about it.
    pub page: String,
    pub state: UpdateState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateState {
    /// It can be fetched.
    Found,
    /// It is here, and its setup can start.
    Fetched,
    /// This copy came from the zip, so the user fetches the next one from its page.
    OnItsPage,
}

/// What the window hears of a download or of the start of the setup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateNews {
    /// So many bytes are here.
    Fetched(u64),
    /// Files are being copied. The setup starts after that.
    WaitsForFiles,
    /// The last one. After [`Updates::install`] the app should end now: the setup opens it again.
    Done,
    /// The last one, with a short reason. The app stays as it is.
    Failed(&'static str),
}

/// What was asked, or a short reason why not.
type Answer<T> = Result<T, &'static str>;

impl Updates {
    pub(crate) fn new(shared: &Shared) -> Self {
        Self::with(&shared.data, None, UpdateKey::of_the_app(), env!("CARGO_PKG_VERSION"), program::has_uninstaller)
    }

    /// For tests: with a key and a version of their own, and a plugin if they bring one.
    pub fn with(
        data: &Path,
        plugin: Option<Plugin>,
        key: Option<UpdateKey>,
        own: &str,
        can_replace: fn() -> bool,
    ) -> Self {
        let folder = data.join("updates");
        let plugin = plugin.unwrap_or_else(|| Plugin::new("updater", data));
        Self(Arc::new(Inner { folder, plugin, key, own: own.parse().ok(), can_replace, work: Mutex::default() }))
    }

    /// Whether this version can look for updates at all. Without it, no switch and no button should show.
    pub fn are_possible(&self) -> bool {
        self.0.key.is_some()
    }

    /// Asks GitHub for the newest version. `None` when this is the newest.
    pub fn look(&self) -> io::Result<Running<Answer<Option<Update>>>> {
        let inner = self.0.clone();
        Running::start("look for updates", move |events, cancel| _ = events.send(inner.look(cancel)))
    }

    /// Like [`Self::look`], but only when nobody has looked for a day. For the switch in the settings.
    pub fn look_again(&self) -> io::Result<Running<Answer<Option<Update>>>> {
        let inner = self.0.clone();
        Running::start("look for updates", move |events, cancel| {
            let looked = fs::metadata(inner.folder.join(NEWEST)).and_then(|file| file.modified());
            // A clock that was set back must not stop this for good.
            let is_fresh =
                looked.is_ok_and(|at| SystemTime::now().duration_since(at).is_ok_and(|age| age < LOOK_AGAIN));
            if !is_fresh {
                events.send(inner.look(cancel));
            }
        })
    }

    /// What was found the last time, without asking anybody.
    pub fn known(&self) -> io::Result<Running<Option<Update>>> {
        let inner = self.0.clone();
        Running::start("known update", move |events, _| _ = events.send(inner.known().map(|(_, update)| update)))
    }

    /// Fetches the version that was found last. Dropping the job stops it.
    pub fn fetch(&self) -> io::Result<Running<UpdateNews>> {
        let inner = self.0.clone();
        Running::start("fetch update", move |events, cancel| {
            let result = inner.fetch(events, cancel);
            events.send(result.map_or_else(UpdateNews::Failed, |()| UpdateNews::Done));
        })
    }

    /// Starts the setup of the version that was fetched, once no file is being copied, moved or deleted. After
    /// [`UpdateNews::Done`] no such work begins any more, and the app has to end.
    pub fn install(&self, operations: &Operations) -> io::Result<Running<UpdateNews>> {
        let (inner, turn) = (self.0.clone(), operations.join_line());
        Running::start("install update", move |events, cancel| {
            if !turn.is_now() {
                events.send(UpdateNews::WaitsForFiles);
            }
            if !turn.wait(&|| cancel.is_stopped()) {
                return;
            }
            match inner.install() {
                Ok(()) => {
                    // Keeps its place in the line until the app has ended.
                    std::mem::forget(turn);
                    events.send(UpdateNews::Done);
                }
                Err(code) => _ = events.send(UpdateNews::Failed(code)),
            }
        })
    }

    /// The version whose setup was started but which does not run now. Told once. Removes what is not needed.
    pub fn after_start(&self) -> io::Result<Running<Option<String>>> {
        let inner = self.0.clone();
        Running::start("after update", move |events, _| _ = events.send(inner.after_start()))
    }
}

impl Inner {
    fn look(&self, cancel: &Cancel) -> Answer<Option<Update>> {
        let _one = self.work.lock().unwrap_or_else(PoisonError::into_inner);
        logged(events::UPDATE_CHECK, || {
            let key = self.key.as_ref().ok_or("no_key")?;
            let text = self.ask(&UpdateQuestion::Look { file: signed_name() }, cancel, &mut |_| ())?;
            let update = SignedUpdate::read(&text, key).ok_or("not_signed")?;
            // An older one than we saw before is an old file that somebody shows us again.
            if self.newest().is_none_or(|(known, _)| known.version <= update.version) {
                fs::create_dir_all(&self.folder).map_err(|_| "not_saved")?;
                fs::write(self.folder.join(NEWEST), text).map_err(|_| "not_saved")?;
            }
            Ok(self.known().map(|(_, update)| update))
        })
    }

    /// What was found last and signed right, whether it is newer or not.
    fn newest(&self) -> Option<(SignedUpdate, &UpdateKey)> {
        let key = self.key.as_ref()?;
        let text = fs::read_to_string(self.folder.join(NEWEST)).ok()?;
        SignedUpdate::read(&text, key).map(|update| (update, key))
    }

    /// The newer version that we know of, and where its setup is or will be.
    fn known(&self) -> Option<(SignedUpdate, Update)> {
        let (signed, _) = self.newest().filter(|(signed, _)| self.own.is_some_and(|own| own < signed.version))?;
        let is_here = fs::metadata(self.setup(&signed)).is_ok_and(|file| file.len() == signed.bytes);
        let state = match (self.can_replace)() {
            false => UpdateState::OnItsPage,
            true if is_here => UpdateState::Fetched,
            true => UpdateState::Found,
        };
        let version = signed.version.to_string();
        let update = Update { page: format!("{PAGE}{version}"), version, bytes: signed.bytes, state };
        Some((signed, update))
    }

    fn setup(&self, signed: &SignedUpdate) -> PathBuf {
        self.folder.join(signed.file())
    }

    fn fetch(&self, events: &Events<UpdateNews>, cancel: &Cancel) -> Answer<()> {
        let _one = self.work.lock().unwrap_or_else(PoisonError::into_inner);
        logged(events::UPDATE_FETCH, || {
            let (signed, _) = self.known().ok_or("nothing_new")?;
            let (part, setup) = (self.folder.join("part"), self.setup(&signed));
            // An older one that was never installed.
            self.remove_setups();
            let question = UpdateQuestion::Download {
                version: signed.version.to_string(),
                file: signed.file().into(),
                bytes: signed.bytes,
                to: part.clone(),
            };
            let fetched = self.ask(&question, cancel, &mut |done| _ = events.send(UpdateNews::Fetched(done)));
            let fetched = fetched.and_then(|_| {
                let mut file = File::open(&part).map_err(|_| "not_saved")?;
                if signed.is_right(&mut file) { Ok(()) } else { Err("not_signed") }
            });
            let fetched = fetched.and_then(|()| fs::rename(&part, setup).map_err(|_| "not_saved"));
            if fetched.is_err() {
                // The plugin may have ended before it could.
                let _ = fs::remove_file(part);
            }
            fetched
        })
    }

    fn install(&self) -> Answer<()> {
        logged(events::UPDATE_INSTALL, || {
            let (signed, update) = self.known().ok_or("nothing_new")?;
            if update.state != UpdateState::Fetched {
                return Err("not_fetched");
            }
            let setup = self.setup(&signed);
            // Held until the setup runs, so that nobody can put another file in its place after the check.
            let file = File::options().read(true).share_mode(SHARE_READ).open(&setup);
            let mut file = file.map_err(|_| "not_fetched")?;
            if !signed.is_right(&mut file) {
                drop(file);
                let _ = fs::remove_file(&setup);
                return Err("not_signed");
            }
            fs::write(self.folder.join(STARTED), &update.version).map_err(|_| "not_saved")?;
            program::start_setup(&setup).map_err(|_| {
                let _ = fs::remove_file(self.folder.join(STARTED));
                "not_started"
            })
        })
    }

    fn after_start(&self) -> Option<String> {
        let started = fs::read_to_string(self.folder.join(STARTED)).ok();
        let _ = fs::remove_file(self.folder.join(STARTED));
        let _ = fs::remove_file(self.folder.join("part"));
        if self.known().is_none() {
            self.remove_setups();
        }
        let started = started?.parse::<Version>().ok()?;
        self.own.is_some_and(|own| own < started).then(|| started.to_string())
    }

    /// The setups that brought us here. What we looked up last stays, so that we do not look again today.
    fn remove_setups(&self) {
        let Ok(files) = fs::read_dir(&self.folder) else { return };
        for file in files.flatten().filter(|file| file.path().extension().is_some_and(|ending| ending == "exe")) {
            // One that is still in use goes the next time.
            let _ = fs::remove_file(file.path());
        }
    }

    fn ask(&self, question: &UpdateQuestion, cancel: &Cancel, on_part: &mut dyn FnMut(u64)) -> Answer<UpdateAnswer> {
        self.plugin.call(question, SILENCE, &|| cancel.is_stopped(), on_part).map_err(|error| match error {
            PluginError::Failed(code) => *CODES.iter().find(|known| **known == code).unwrap_or(&"plugin_failed"),
            error => error.code(),
        })
    }
}

/// What the plugin may say. Anything else is not repeated.
const CODES: [&str; 9] =
    ["offline", "no_release", "refused", "cut_off", "too_big", "not_secure", "disk_full", "access_denied", "not_saved"];

fn logged<T>(event: &'static str, work: impl FnOnce() -> Answer<T>) -> Answer<T> {
    let job = Job::start(event);
    let result = work();
    match &result {
        Ok(_) => job.done(None),
        // The log then says "cancelled".
        Err("stopped") => drop(job),
        Err(code) => job.failed(code),
    }
    result
}

#[cfg(test)]
#[path = "../tests/unit/updates.rs"]
mod tests;
