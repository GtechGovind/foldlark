//! Suggestions for Home, pins, and the history they come from. Nothing here leaves this PC.
//!
//! Pins and "never suggest" rules live in memory and are saved after each change. So a rule counts
//! from the moment it is made, and no list ranked afterwards can break it.

use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant, SystemTime},
};

use async_channel::{Receiver, Sender};
use backend_core::{
    home::{AppUse, Fits, Known, Never, NeverSuggest, Reason, Suggestion, Together, Use, UseAction, rank},
    items::{ItemKind, ItemPath},
    logs::{Job, events},
    navigation::is_remote,
    store::{SavedPin, Store, StoreError},
};
pub use backend_system::drives::{Drive, DriveKind, DriveState, Volume};
use backend_system::{
    apps::{Look, is_on_network, last_starts, list_apps, look, recent_items, start_of_today},
    drives::list_drives,
};

use crate::{
    Cancel, Events, Running, Shared,
    newest::newest,
    operations::protected_places,
    remote::places::{self, is_known},
};

/// Installed apps change rarely, and listing them takes Windows a moment.
const APPS_STAY_KNOWN: Duration = Duration::from_secs(10 * 60);
/// Files we look at to learn whether they were edited after they were opened.
const MOST_LOOKS: usize = 300;
/// Files shown for each connected drive.
const NEWEST: usize = 5;

/// Home and pins.
#[derive(Clone)]
pub struct Home {
    shared: Shared,
    memory: Arc<Mutex<Memory>>,
}

#[derive(Default)]
struct Memory {
    /// False until the database was read. Before that nothing may be shown or saved.
    is_loaded: bool,
    pins: Vec<Pin>,
    never: NeverSuggest,
    listeners: Vec<Sender<Vec<Pin>>>,
    /// Installed apps, their names, and when we asked.
    apps: Option<(Instant, NamedApps)>,
    /// Whether network items were there the last time, so the first list need not wait for them.
    network: HashMap<ItemPath, bool>,
    /// Roots of the drives that can be unplugged and are connected now.
    devices: Vec<ItemPath>,
    /// Folders for everything, such as Downloads. Asked for once.
    plain: Option<Vec<ItemPath>>,
}

type NamedApps = Vec<(AppUse, String)>;

/// A file or folder the user keeps at hand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pin {
    pub path: ItemPath,
    pub kind: ItemKind,
    pub state: PinState,
    /// The group it is in. Those without one come first, and each group stays together.
    pub group: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinState {
    Ready,
    /// Its drive or network folder does not answer now.
    Offline,
    /// It was deleted, moved or renamed.
    Gone,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HomeEvent {
    /// From saved data at first, then once more with what Windows knows now.
    Page(Page),
    /// The saved choices could not be read, so nothing is suggested: it could be something the user hid.
    Failed(&'static str),
}

/// What Home suggests, best first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub files: Vec<SuggestedItem>,
    pub folders: Vec<SuggestedItem>,
    pub apps: Vec<SuggestedApp>,
    /// What was used together and can be opened again at once.
    pub together: Vec<SuggestedGroup>,
    /// Nothing more will come.
    pub is_complete: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuggestedItem {
    pub path: ItemPath,
    pub reason: Reason,
    /// The latest use of the item itself.
    pub used: Option<SystemTime>,
}

/// Files and apps that were used together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuggestedGroup {
    /// The folder all files are in, or `None` for what was open at the same time.
    pub project: Option<ItemPath>,
    pub files: Vec<ItemPath>,
    /// The id and the name of each app.
    pub apps: Vec<(String, String)>,
    pub used: SystemTime,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuggestedApp {
    pub id: String,
    pub name: String,
    pub reason: Reason,
}

/// Asks Windows, given our history and the apps we knew. Tests answer themselves.
type Ask = fn(&Home, &[Use], &NamedApps, &Cancel) -> FromWindows;

/// What Windows told us. `None` means it could not be read, so the saved copy stays.
#[derive(Default)]
struct FromWindows {
    recent: Option<Vec<Use>>,
    apps: Option<NamedApps>,
}

impl Home {
    pub(crate) fn new(shared: &Shared) -> Self {
        Self { shared: shared.clone(), memory: Arc::default() }
    }

    /// Remembers that the user opened a file or folder. Returns at once.
    pub fn opened(&self, path: &Path, is_folder: bool) {
        let kind = if is_folder { ItemKind::Folder } else { ItemKind::File };
        let one = Use { path: path.to_owned(), kind, action: UseAction::Opened, time: SystemTime::now(), app: None };
        let home = self.clone();
        // Losing one line of history changes only the order on Home, so the user is not told.
        let _ = thread::Builder::new().name("home-opened".into()).spawn(move || {
            home.remember(|store| store.add_use(&one));
        });
    }

    /// Remembers that the user started an app from here, by its id. Returns at once.
    pub fn started(&self, app: &str) {
        let (home, app, now) = (self.clone(), app.to_owned(), SystemTime::now());
        // As above, a lost line only changes the order.
        let _ = thread::Builder::new().name("home-started".into()).spawn(move || {
            // An empty name keeps the one in the database.
            let name = home.app_name(&app).unwrap_or_default();
            home.remember(|store| store.add_app_start(&app, &name, now));
        });
    }

    /// Saves something the user can do without, so a failure is only logged.
    fn remember(&self, work: impl FnOnce(&Store) -> Result<(), StoreError>) {
        let job = Job::start(events::HOME_SAVE);
        match self.shared.with_store(|store| work(store)).and_then(|saved| saved) {
            Ok(()) => job.done(None),
            Err(error) => job.failed(error.code()),
        }
    }

    /// Ranks what is worth showing now.
    pub fn page(&self) -> io::Result<Running<HomeEvent>> {
        let home = self.clone();
        Running::start("home", move |events, cancel| home.send_pages(events, cancel, Self::ask_windows))
    }

    /// Tells which drives that can be unplugged are connected. The next page looks at them.
    pub fn plugged_in(&self, roots: Vec<ItemPath>) {
        self.memory().devices = roots;
    }

    /// The newest files on such a drive, without those that the user hid.
    pub fn newest_on(&self, root: ItemPath) -> io::Result<Running<Vec<SuggestedItem>>> {
        let home = self.clone();
        Running::start("home-newest", move |events, cancel| {
            // Without the rules a file could show that the user has hidden.
            if home.load().is_err() {
                return;
            }
            let job = Job::start(events::HOME_DEVICE);
            let never = home.never_rules();
            let is_hidden = |path: &Path| never.iter().any(|rule| hides(rule, path, ItemKind::File));
            let found = newest(&root, NEWEST, SystemTime::now(), &is_hidden, &|| cancel.is_stopped());
            if cancel.is_stopped() {
                return;
            }
            job.done(Some(found.len() as u64));
            let reason = Reason::OnThisDevice(root.clone());
            let item = |(path, time)| SuggestedItem { path, reason: reason.clone(), used: Some(time) };
            events.send(found.into_iter().map(item).collect());
        })
    }

    /// The folders used last, newest first, then pinned ones. Only what Home may show. Not for the window's thread.
    pub(crate) fn recent_folders(&self, most: usize) -> Vec<ItemPath> {
        // Without the rules it could be something the user hid.
        if self.load().is_err() {
            return Vec::new();
        }
        let Ok(Ok(saved)) = self.shared.with_store(|store| store.home()) else { return Vec::new() };
        let mut uses: Vec<Use> = saved.history.into_iter().chain(saved.windows_recent).collect();
        uses.sort_by_key(|one| std::cmp::Reverse(one.time));
        let (pins, never) = (self.pins(), self.never_rules());
        let is_hidden = |path: &Path, kind| never.iter().any(|rule| hides(rule, path, kind));
        let used = uses.into_iter().filter(|one| !is_hidden(&one.path, one.kind));
        let used = used.filter_map(|one| match one.kind {
            ItemKind::Folder => Some(one.path),
            ItemKind::File => one.path.parent().map(Path::to_owned),
        });
        let pinned = pins.into_iter().filter(|pin| pin.kind == ItemKind::Folder).map(|pin| pin.path);
        let mut folders: Vec<ItemPath> = Vec::new();
        for folder in used.chain(pinned) {
            if folders.len() == most {
                break;
            }
            let is_known = folders.iter().any(|known| is_same(known, &folder));
            // One on the network could make everybody wait. Whoever opens it finds out.
            let is_there =
                || is_on_network(&folder) || matches!(look(&folder), Look::There { kind: ItemKind::Folder, .. });
            if !is_known && !is_hidden(&folder, ItemKind::Folder) && is_there() {
                folders.push(folder);
            }
        }
        folders
    }

    /// The drives of this PC: each at once, and again when it answers.
    pub fn drives(&self) -> io::Result<Running<Drive>> {
        Running::start("home-drives", |events, cancel| {
            // The failure is logged there. Home then shows no drives, and the sidebar tells why.
            let _ = list_drives(&|| cancel.is_stopped(), &mut |drive| _ = events.send(drive));
        })
    }

    /// The pins in the user's order. Empty until they were read, see [`Self::watch_pins`].
    pub fn pins(&self) -> Vec<Pin> {
        self.memory().pins.clone()
    }

    /// Sends all pins as soon as they are read, and again after every change.
    pub fn watch_pins(&self) -> Receiver<Vec<Pin>> {
        let (sender, receiver) = async_channel::unbounded();
        let mut memory = self.memory();
        memory.listeners.push(sender.clone());
        if memory.is_loaded {
            // The channel is new and has no limit, so this cannot fail.
            let _ = sender.try_send(memory.pins.clone());
        }
        drop(memory);
        let home = self.clone();
        // Without a thread the pins come with the next page.
        let _ = thread::Builder::new().name("home-pins".into()).spawn(move || {
            // A failure is logged by the store and shown on Home.
            if home.load().is_ok() {
                home.check_pins();
            }
        });
        receiver
    }

    /// Adds a pin at the end. Like all changes here it is saved in the background, and an error code comes if that failed.
    pub fn pin(&self, path: &Path) -> io::Result<Running<&'static str>> {
        let (home, path) = (self.clone(), path.to_owned());
        Running::start("home-pin", move |events, _| {
            let there = |folder| (if folder { ItemKind::Folder } else { ItemKind::File }, PinState::Ready);
            let (kind, state) = match look(&path) {
                _ if is_remote(&path) => there(places::is_folder(&path)),
                Look::There { kind, .. } => (kind, PinState::Ready),
                Look::Gone => (ItemKind::Folder, PinState::Gone),
                Look::Unreachable => (ItemKind::Folder, PinState::Offline),
            };
            home.save(events, |memory| {
                if !memory.pins.iter().any(|pin| is_same(&pin.path, &path)) {
                    memory.pins.push(Pin { path, kind, state, group: None });
                }
            });
        })
    }

    /// Adds pins at the end and returns how many are new. Waits for the disk.
    pub(crate) fn add_pins(&self, paths: &[PathBuf]) -> Result<usize, StoreError> {
        let mut added = 0;
        self.save_now(|memory| {
            for path in paths {
                if !memory.pins.iter().any(|pin| is_same(&pin.path, path)) {
                    memory.pins.push(Pin {
                        path: path.clone(),
                        kind: ItemKind::Folder,
                        state: PinState::Ready,
                        group: None,
                    });
                    added += 1;
                }
            }
        })?;
        Ok(added)
    }

    pub fn unpin(&self, path: &Path) -> io::Result<Running<&'static str>> {
        let path = path.to_owned();
        self.change(move |memory| memory.pins.retain(|pin| !is_same(&pin.path, &path)))
    }

    /// Moves a pin so that it becomes number `place`, counted from 0. It joins the group of the one that was there.
    pub fn move_pin(&self, path: &Path, place: usize) -> io::Result<Running<&'static str>> {
        let path = path.to_owned();
        self.change(move |memory| {
            if let Some(old) = memory.pins.iter().position(|pin| is_same(&pin.path, &path)) {
                let place = place.min(memory.pins.len() - 1);
                let group = memory.pins[place].group.clone();
                let pin = memory.pins.remove(old);
                memory.pins.insert(place, Pin { group, ..pin });
            }
        })
    }

    /// Puts a pin at the end of a group, which begins with its first pin. `None` takes it out of its group.
    pub fn group_pin(&self, path: &Path, group: Option<String>) -> io::Result<Running<&'static str>> {
        let path = path.to_owned();
        self.change(move |memory| {
            if let Some(old) = memory.pins.iter().position(|pin| is_same(&pin.path, &path)) {
                let pin = memory.pins.remove(old);
                memory.pins.push(Pin { group: group.filter(|name| !name.trim().is_empty()), ..pin });
            }
        })
    }

    /// Gives a group another name, or takes all its pins out of it for `None`.
    pub fn rename_group(&self, group: &str, name: Option<String>) -> io::Result<Running<&'static str>> {
        let group = group.to_owned();
        self.change(move |memory| {
            let name = name.filter(|name| !name.trim().is_empty());
            let own = memory.pins.iter_mut().filter(|pin| pin.group.as_ref() == Some(&group));
            own.for_each(|pin| pin.group.clone_from(&name));
        })
    }

    /// Hides something from now on. Pages asked for after this call follow the rule.
    pub fn never_suggest(&self, rule: Never) -> io::Result<Running<&'static str>> {
        self.change(move |memory| memory.never.add(rule))
    }

    /// Takes a rule back.
    pub fn suggest_again(&self, rule: &Never) -> io::Result<Running<&'static str>> {
        let rule = rule.clone();
        self.change(move |memory| memory.never.remove(&rule))
    }

    /// All "never suggest" rules, oldest first.
    pub fn never_rules(&self) -> Vec<Never> {
        self.memory().never.rules().to_vec()
    }

    /// The name of an installed app, once Windows has told us.
    pub fn app_name(&self, id: &str) -> Option<String> {
        let memory = self.memory();
        let (_, apps) = memory.apps.as_ref()?;
        apps.iter().find(|(app, _)| app.id == id).map(|(_, name)| name.clone())
    }

    /// Changes the memory at once when it is loaded, otherwise after loading. Then saves.
    fn change(&self, change: impl FnOnce(&mut Memory) + Send + 'static) -> io::Result<Running<&'static str>> {
        let mut memory = self.memory();
        let later = if memory.is_loaded {
            memory.apply(change);
            None
        } else {
            Some(change)
        };
        drop(memory);
        let home = self.clone();
        Running::start("home-save", move |events, _| {
            home.save(events, |memory| {
                if let Some(change) = later {
                    change(memory);
                }
            });
        })
    }

    /// Saves what the memory holds after `change`. The last save always has the newest choices.
    fn save(&self, events: &Events<&'static str>, change: impl FnOnce(&mut Memory)) {
        if let Err(error) = self.save_now(change) {
            events.send(error.code());
        }
    }

    fn save_now(&self, change: impl FnOnce(&mut Memory)) -> Result<(), StoreError> {
        let job = Job::start(events::HOME_SAVE);
        let saved = self.load().and_then(|()| {
            self.memory().apply(change);
            self.shared.with_store(|store| {
                let memory = self.memory();
                let pins: Vec<_> = memory
                    .pins
                    .iter()
                    .map(|pin| SavedPin { path: pin.path.clone(), kind: pin.kind, group: pin.group.clone() })
                    .collect();
                let never = memory.never.clone();
                drop(memory);
                store.save_home_choices(&pins, &never)
            })?
        });
        match &saved {
            Ok(()) => job.done(None),
            Err(error) => job.failed(error.code()),
        }
        saved
    }

    /// Reads pins and rules the first time.
    fn load(&self) -> Result<(), StoreError> {
        if self.memory().is_loaded {
            return Ok(());
        }
        let saved = self.shared.with_store(|store| store.home())??;
        let mut memory = self.memory();
        if !memory.is_loaded {
            let pin = |SavedPin { path, kind, group }| Pin { path, kind, state: PinState::Ready, group };
            memory.pins = saved.pins.into_iter().map(pin).collect();
            memory.never = saved.never;
            memory.is_loaded = true;
            memory.tell();
        }
        Ok(())
    }

    fn send_pages(&self, events: &Events<HomeEvent>, cancel: &Cancel, ask: Ask) {
        let result = (|| {
            self.load()?;
            let asked = SystemTime::now();
            let saved = self.shared.with_store(|store| store.home())??;
            let (history, mut recent, mut apps) = (saved.history, saved.windows_recent, saved.apps);
            let Some(page) = self.rank(&history, &recent, &apps, false, cancel) else { return Ok(()) };
            if !events.send(HomeEvent::Page(page)) {
                return Ok(());
            }
            self.check_pins();
            let new = ask(self, &history, &apps, cancel);
            if cancel.is_stopped() {
                return Ok(());
            }
            recent = new.recent.unwrap_or(recent);
            apps = new.apps.unwrap_or(apps);
            if let Some(page) = self.rank(&history, &recent, &apps, true, cancel) {
                events.send(HomeEvent::Page(page));
            }
            // This copy only makes the next start quicker. A disk that is full now is reported by the next choice.
            self.remember(|store| store.save_windows_uses(&recent, &apps, asked));
            Ok(())
        })();
        if let Err(error) = result {
            let error: StoreError = error;
            events.send(HomeEvent::Failed(error.code()));
        }
    }

    /// `is_complete` is false for the first page, which must not wait for the network.
    fn rank(
        &self,
        history: &[Use],
        windows_recent: &[Use],
        apps: &NamedApps,
        is_complete: bool,
        cancel: &Cancel,
    ) -> Option<Page> {
        let memory = self.memory();
        let (pins, never) = (memory.pins.iter().map(|pin| pin.path.clone()).collect::<Vec<_>>(), memory.never.clone());
        let (devices, everyday) = (memory.devices.clone(), memory.plain.clone());
        drop(memory);
        let everyday = everyday.unwrap_or_else(|| {
            let folders = protected_places().user;
            self.memory().plain = Some(folders.clone());
            folders
        });
        let exists = |path: &Path| {
            if let Some(is_there) = is_known(path) {
                return is_there;
            }
            if !is_on_network(path) {
                return matches!(look(path), Look::There { .. });
            }
            if !is_complete {
                return self.memory().network.get(path).copied().unwrap_or(false);
            }
            let is_there = matches!(look(path), Look::There { .. });
            self.memory().network.insert(path.to_owned(), is_there);
            is_there
        };
        let app_uses: Vec<AppUse> = apps.iter().map(|(app, _)| app.clone()).collect();
        let known = Known {
            history,
            windows_recent,
            pins: &pins,
            apps: &app_uses,
            never: &never,
            fits: Some(Fits { devices: &devices, plain: &everyday }),
            now: SystemTime::now(),
            today_started: start_of_today(),
        };
        let found = rank(&known, &exists, &|| cancel.is_stopped())?;
        let mut last_uses: HashMap<PathBuf, SystemTime> = HashMap::new();
        for one in history.iter().chain(windows_recent) {
            let last = last_uses.entry(plain(&one.path).into()).or_insert(one.time);
            *last = one.time.max(*last);
        }
        let item = |one: Suggestion<ItemPath>| SuggestedItem {
            used: last_uses.get(Path::new(&plain(&one.what))).copied(),
            path: one.what,
            reason: one.reason,
        };
        let name =
            |id: &str| apps.iter().find(|(app, name)| app.id == id && !name.is_empty()).map(|(_, name)| name.clone());
        // An app that was removed has no name, and cannot be started.
        let group = |one: Together| {
            let apps: Vec<_> = one.apps.into_iter().filter_map(|id| Some((id.clone(), name(&id)?))).collect();
            let group = SuggestedGroup { project: one.project, files: one.files, apps, used: one.used };
            (group.files.len() + group.apps.len() > 1).then_some(group)
        };
        Some(Page {
            together: found.together.into_iter().filter_map(group).collect(),
            files: found.files.into_iter().map(item).collect(),
            folders: found.folders.into_iter().map(item).collect(),
            apps: found
                .apps
                .into_iter()
                .filter_map(|app| Some(SuggestedApp { name: name(&app.what)?, id: app.what, reason: app.reason }))
                .collect(),
            is_complete,
        })
    }

    /// Asks Windows for recent items and for apps with their last start.
    fn ask_windows(&self, history: &[Use], before: &NamedApps, cancel: &Cancel) -> FromWindows {
        let stopped = || cancel.is_stopped();
        let job = Job::start(events::HOME_WINDOWS);
        let mut problem = None;
        let recent = recent_items(&stopped).map_err(|error| problem = Some(error)).ok().map(|items| {
            let opened = items.into_iter().map(|item| Use {
                path: item.path,
                kind: item.kind,
                action: UseAction::Opened,
                time: item.opened,
                app: None,
            });
            let mut uses: Vec<Use> = opened.collect();
            uses.extend(self.find_edits(history.iter().chain(&uses), cancel));
            uses
        });
        let known = self.memory().apps.clone().filter(|(asked, _)| asked.elapsed() < APPS_STAY_KNOWN);
        let mut apps = known.map(|(_, apps)| apps);
        if apps.is_none() {
            let mut all = Vec::new();
            let add = &mut |batch: Vec<_>| all.extend(batch);
            let listed = list_apps(&stopped, add);
            if let Err(error) = listed {
                problem = Some(error);
            } else if !cancel.is_stopped() {
                let app = |app: backend_system::apps::App| (AppUse { id: app.launch_id, last_used: None }, app.name);
                let named: NamedApps = all.into_iter().map(app).collect();
                self.memory().apps = Some((Instant::now(), named.clone()));
                apps = Some(named);
            }
        }
        if let Some(apps) = &mut apps {
            let starts = last_starts();
            apps.retain_mut(|(app, name)| {
                let shortcut = starts.get(&format!("{}.lnk", name.to_lowercase()));
                let from_windows = starts.get(&app.id.to_lowercase()).max(shortcut).copied();
                let known = before.iter().find(|(old, _)| old.id == app.id).and_then(|(old, _)| old.last_used);
                app.last_used = from_windows.max(known);
                app.last_used.is_some()
            });
        }
        // The page still works with the saved copy, so the user is not told.
        match problem {
            _ if cancel.is_stopped() => drop(job),
            Some(error) => job.failed(error.code()),
            None => job.done(None),
        }
        FromWindows { recent, apps }
    }

    /// A file that changed after it was opened was edited. Windows does not say so itself.
    fn find_edits<'a>(&self, uses: impl Iterator<Item = &'a Use>, cancel: &Cancel) -> Vec<Use> {
        let never = self.never_rules();
        let mut first_opened: HashMap<&Path, SystemTime> = HashMap::new();
        for one in uses.filter(|one| one.kind == ItemKind::File) {
            if first_opened.len() == MOST_LOOKS || never.iter().any(|rule| hides(rule, &one.path, one.kind)) {
                continue;
            }
            let first = first_opened.entry(&one.path).or_insert(one.time);
            *first = one.time.min(*first);
        }
        let edited = first_opened.into_iter().filter_map(|(path, opened)| {
            if cancel.is_stopped() || is_known(path).is_some() || is_on_network(path) {
                return None;
            }
            let Look::There { kind: ItemKind::File, modified: Some(time) } = look(path) else { return None };
            // Saved times have no parts of a second.
            (time > opened + Duration::from_secs(1)).then(|| Use {
                path: path.to_owned(),
                kind: ItemKind::File,
                action: UseAction::Edited,
                time,
                app: None,
            })
        });
        edited.collect()
    }

    /// Finds out which pins can be opened now, and tells when that changed.
    fn check_pins(&self) {
        let look = |pin: &Pin| match is_known(&pin.path) {
            Some(true) => Look::There { kind: pin.kind, modified: None },
            Some(false) => Look::Gone,
            None => look(&pin.path),
        };
        let looks: Vec<_> = self.pins().into_iter().map(|pin| (look(&pin), pin.path)).collect();
        let mut memory = self.memory();
        let before = memory.pins.clone();
        for (look, path) in looks {
            // It may have been unpinned in the meantime.
            let Some(pin) = memory.pins.iter_mut().find(|pin| pin.path == path) else { continue };
            pin.state = match look {
                Look::There { kind, .. } => {
                    pin.kind = kind;
                    PinState::Ready
                }
                Look::Gone => PinState::Gone,
                Look::Unreachable => PinState::Offline,
            };
        }
        if memory.pins != before {
            memory.tell();
        }
    }

    fn memory(&self) -> MutexGuard<'_, Memory> {
        self.memory.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Memory {
    fn apply(&mut self, change: impl FnOnce(&mut Self)) {
        let before = self.pins.clone();
        change(self);
        self.keep_groups_together();
        if self.pins != before {
            self.tell();
        }
    }

    /// Pins without a group first, then each group where its first pin is.
    fn keep_groups_together(&mut self) {
        let mut groups: Vec<Option<String>> = vec![None];
        for pin in &self.pins {
            if !groups.contains(&pin.group) {
                groups.push(pin.group.clone());
            }
        }
        self.pins.sort_by_key(|pin| groups.iter().position(|group| *group == pin.group));
    }

    /// Sends the pins to everyone who still listens.
    fn tell(&mut self) {
        let pins = &self.pins;
        self.listeners.retain(|listener| listener.try_send(pins.clone()).is_ok());
    }
}

/// Whether `rule` hides this file or folder. A test holds it to the same answers as the ranking.
pub fn hides(rule: &Never, path: &Path, kind: ItemKind) -> bool {
    match rule {
        Never::Item(item) => is_same(item, path),
        Never::Folder(folder) => !folder.as_os_str().is_empty() && Path::new(&plain(path)).starts_with(plain(folder)),
        Never::FileType(ending) => {
            kind == ItemKind::File
                && Path::new(&plain(path))
                    .extension()
                    .is_some_and(|own| own.to_string_lossy() == ending.trim_start_matches('.').to_lowercase())
        }
        Never::App(_) => false,
    }
}

pub(crate) fn is_same(one: &Path, other: &Path) -> bool {
    one == other || Path::new(&plain(one)) == Path::new(&plain(other))
}

/// Small letters and no long-path mark. `Path` itself takes care of slashes.
fn plain(path: &Path) -> String {
    let text = path.to_string_lossy().to_lowercase();
    match (text.strip_prefix(r"\\?\unc\"), text.strip_prefix(r"\\?\")) {
        (Some(network), _) => format!(r"\\{network}"),
        (_, Some(rest)) => rest.to_owned(),
        _ => text,
    }
}

#[cfg(test)]
#[path = "../tests/unit/home.rs"]
mod tests;
