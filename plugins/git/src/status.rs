//! The states of everything directly inside one folder.

use std::{
    collections::HashSet,
    fs,
    path::{Component, Path},
    sync::{
        OnceLock,
        mpsc::{RecvTimeoutError, channel},
    },
    thread,
    time::Duration,
};

use plugin_api::git::{Answer, Head, NO_REPOSITORY, Part, State};
use rayon::{ThreadPool, ThreadPoolBuilder, prelude::*};

use crate::{
    state::{Committed, Folder, Kind, Listed, Look, Reader, list},
    store::{Index, Kept, Objects, Problem, Repository, checked_out, tree_of},
};

/// States in one message.
const MANY: usize = 5_000;
/// The app hears this often that the work goes on.
pub const BEAT: Duration = Duration::from_millis(500);

static KEPT: OnceLock<Kept> = OnceLock::new();

/// A folder in its repository, or none when it is ignored as a whole.
pub struct Place {
    pub repository: Repository,
    pub index: std::sync::Arc<Index>,
    pub folder: Option<Folder>,
}

/// Goes down from the top of the repository, because rules on the way count too.
pub fn place(folder: &Path) -> Result<Place, Problem> {
    // The real path has the names as they are written on the disk, and no links.
    let real = fs::canonicalize(folder).map_err(|_| "not_found")?;
    let repository = Repository::around(&real)?;
    let index = KEPT.get_or_init(Kept::default).get(&repository)?;
    let mut now = Folder::top(&repository, &index);
    let inside = real.strip_prefix(&repository.root).map_err(|_| NO_REPOSITORY)?;
    for part in inside.components() {
        let Component::Normal(name) = part else { return Err(NO_REPOSITORY) };
        let name = name.to_string_lossy();
        if name.eq_ignore_ascii_case(".git") {
            return Err(NO_REPOSITORY);
        }
        let below = match now.known(&index).find(&name) {
            Some(Kind::Folder(below)) => below.clone(),
            _ if now.ignores(&name, true) => {
                return Ok(Place { repository, index, folder: None });
            }
            _ => 0..0,
        };
        now = now.inside(&name, below);
    }
    Ok(Place { repository, index, folder: Some(now) })
}

pub fn status(
    folder: &Path,
    send: &dyn Fn(Part) -> bool,
    stopped: &(dyn Fn() -> bool + Sync),
) -> Result<Answer, Problem> {
    let Place { repository, index, folder: place } = place(folder)?;
    let checked = checked_out(&repository)?;
    let commit = checked.commit.as_ref().map(crate::store::Id::short);
    send(Part::Head(Head { branch: checked.branch, commit, kept_in: repository.own.clone() }));
    let Some(place) = place else {
        let all = list(folder).map_err(|_| "access_denied")?;
        send_states(send, all.into_iter().map(|item| (item.name, State::Ignored)));
        send(Part::FilesDone);
        return Ok(Answer::Status { gone: 0 });
    };

    let objects = Objects::new(&repository);
    let committed = checked.commit.map(|commit| tree_of(&objects, &commit)).transpose();
    // Without it, only what was chosen for the next commit cannot be told.
    let committed = committed.and_then(|top| Committed::open(&objects, &index, top, &place.path)).ok();
    let reader = Reader::default();
    let look = Look { index: &index, stopped, reader: &reader };
    let items = list(&place.on_disk).map_err(|_| "access_denied")?;
    let known = place.known(&index);

    let mut states = Vec::new();
    let mut folders = Vec::new();
    for item in &items {
        if stopped() {
            return Err("stopped");
        }
        let state = match known.find(&item.name) {
            Some(Kind::File(at)) => look.file(&place, item, *at, committed.as_ref()),
            Some(Kind::LeftOut(_)) => None,
            Some(kind @ (Kind::Folder(_) | Kind::Repository(_))) => {
                folders.push((item, Some(kind.clone())));
                None
            }
            None if place.ignores(&item.name, item.is_folder) => Some(State::Ignored),
            None if item.is_folder => {
                folders.push((item, None));
                None
            }
            None => Some(State::New),
        };
        states.extend(state.map(|state| (item.name.clone(), state)));
    }
    send_states(send, states);
    send(Part::FilesDone);

    // The store is read one after the other, and only what the disk does not answer needs it.
    let looked = look_inside(&look, &place, folders, send);
    let staged = looked.into_iter().filter_map(|(name, folder)| {
        let state = look.folder_staged(&folder, name.as_bytes(), committed.as_ref())?;
        Some((name, state))
    });
    send_states(send, staged);

    let here: HashSet<String> = items.iter().map(|item| item.name.to_lowercase()).collect();
    let is_gone = |(name, kind): &&(&[u8], Kind)| {
        matches!(kind, Kind::File(_))
            && look.is_expected(kind)
            && !here.contains(&String::from_utf8_lossy(name).to_lowercase())
    };
    let removed = committed.map_or(0, |committed| committed.removed(&known, &here));
    let gone = known.named().filter(is_gone).count() + removed;
    Ok(Answer::Status { gone: u32::try_from(gone).unwrap_or(u32::MAX) })
}

/// Looks into all folders at the same time and sends each state when it is known. Gives back the folders of the
/// repository in which the disk shows no change.
fn look_inside(
    look: &Look,
    place: &Folder,
    folders: Vec<(&Listed, Option<Kind>)>,
    send: &dyn Fn(Part) -> bool,
) -> Vec<(String, Folder)> {
    let mut same = Vec::new();
    if folders.is_empty() {
        return same;
    }
    let (found, states) = channel();
    let work = move || {
        folders.into_par_iter().for_each_with(found, |found, (item, kind)| {
            let (state, folder) = match kind {
                Some(Kind::Folder(below)) if item.is_folder => {
                    let folder = place.inside(&item.name, below);
                    (look.folder(&folder), Some(folder))
                }
                // A file has taken the place of a folder.
                Some(Kind::Folder(_)) => (Some(State::Changed), None),
                Some(Kind::Repository(at)) => (look.repository(&place.on_disk.join(&item.name), at), None),
                _ => (look.unknown_folder(&place.inside(&item.name, 0..0)), None),
            };
            // Nobody listens any more after a stop.
            let _ = found.send((item.name.clone(), state, folder));
        });
    };
    thread::scope(|scope| {
        scope.spawn(|| match pool() {
            Some(pool) => pool.install(work),
            None => work(),
        });
        loop {
            match states.recv_timeout(BEAT) {
                Ok(first) => {
                    let mut known = Vec::new();
                    for (name, state, folder) in std::iter::once(first).chain(states.try_iter()) {
                        match (state, folder) {
                            (Some(state), _) => known.push((name, state)),
                            (None, Some(folder)) => same.push((name, folder)),
                            (None, None) => {}
                        }
                    }
                    send_states(send, known);
                }
                Err(RecvTimeoutError::Timeout) => _ = send(Part::Busy),
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    });
    same
}

/// Half of the processor at most, because this is never urgent.
fn pool() -> Option<&'static ThreadPool> {
    static POOL: OnceLock<Option<ThreadPool>> = OnceLock::new();
    let make = || {
        let threads = thread::available_parallelism().map_or(1, |all| (all.get() / 2).clamp(1, 8));
        ThreadPoolBuilder::new().num_threads(threads).stack_size(8 << 20).build().ok()
    };
    POOL.get_or_init(make).as_ref()
}

fn send_states(send: &dyn Fn(Part) -> bool, states: impl IntoIterator<Item = (String, State)>) {
    let mut states = states.into_iter().peekable();
    while states.peek().is_some() {
        if !send(Part::States(states.by_ref().take(MANY).collect())) {
            return;
        }
    }
}
