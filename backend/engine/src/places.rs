//! What the address bar offers while somebody types, and where the typed text leads.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use backend_core::{
    items::{ItemKind, ItemPath},
    logs::{Job, events},
    navigation::{List, is_linux, rank_visited, typed_path, with_values},
};
use backend_system::{
    folders::long_path,
    network,
    shell::{self, Special},
};

use crate::{
    Running, Shared,
    drives::{Drives, Found, find},
    home::hides,
};

/// More names than this in one folder are of no use to somebody who types.
const MOST_NAMES: usize = 5_000;

/// Places by their names.
#[derive(Clone)]
pub struct Places(Shared);

/// One suggestion for a typed text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offered {
    /// What the typed letters are compared with.
    pub name: String,
    /// What goes in the box when it is chosen.
    pub text: String,
    pub is_folder: bool,
}

/// Where a typed text leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Folder(PathBuf),
    File(PathBuf),
    /// A place that only File Explorer can show.
    Explorer(PathBuf),
    Gone,
    NotAPlace,
}

impl Places {
    pub(crate) fn new(shared: &Shared) -> Self {
        Self(shared.clone())
    }

    /// Everything in a list, once. A slow network folder answers late, so drop the job when the text changes.
    pub fn suggest(&self, list: List, show_hidden: bool) -> io::Result<Running<Vec<Offered>>> {
        let shared = self.0.clone();
        Running::start("suggest", move |events, cancel| {
            let job = Job::start(events::NAV_SUGGEST);
            let offered = match list {
                List::Folders(folder) => match Drives.folders_in(folder, show_hidden) {
                    Ok(inside) => match inside.next_blocking() {
                        Some(Ok(inside)) => inside.folders.into_iter().map(folder_offer).collect(),
                        // A path that is not there yet has nothing to offer.
                        _ => Vec::new(),
                    },
                    Err(_) => Vec::new(),
                },
                List::Here(folder) => names_in(&folder, show_hidden, &|| cancel.is_stopped()),
                List::Variables => variables(env::vars()),
                List::Special => shell::special_names().into_iter().map(|name| plain(name.clone(), name)).collect(),
                List::Computers => computers(&visited(&shared)),
                List::Shares(computer) => network::shares_of(&computer)
                    .into_iter()
                    .map(|share| plain(share.clone(), format!(r"\\{computer}\{share}\")))
                    .collect(),
                List::Linux(folder) => linux(&folder, show_hidden),
            };
            if !cancel.is_stopped() {
                job.done(Some(offered.len() as u64));
                events.send(offered);
            }
        })
    }

    /// Finds out where a typed text leads. `here` is the open folder, for a name without a path.
    pub fn find(&self, text: String, here: Option<PathBuf>) -> io::Result<Running<Target>> {
        Running::start("find place", move |events, _| {
            events.send(target(&text, here.as_deref()));
        })
    }

    /// All folders that were opened here or in other apps, the most used first.
    pub fn visited(&self) -> io::Result<Running<Vec<PathBuf>>> {
        let shared = self.0.clone();
        Running::start("visited", move |events, _| {
            events.send(visited(&shared));
        })
    }

    /// The value of a name such as APPDATA. Quick: it asks nobody.
    pub fn variable(name: &str) -> Option<String> {
        // A name with one of these cannot exist, and asking for it would be an error.
        if name.is_empty() || name.contains(['=', '\0']) {
            return None;
        }
        env::var(name).ok()
    }
}

/// Without the database there is only nothing to offer. The failure is logged there.
fn visited(shared: &Shared) -> Vec<ItemPath> {
    let Ok(Ok(home)) = shared.with_store(|store| store.home()) else { return Vec::new() };
    let uses = home.history.into_iter().chain(home.windows_recent);
    let folders = uses.filter(|one| {
        let is_hidden = home.never.rules().iter().any(|rule| hides(rule, &one.path, one.kind));
        one.kind == ItemKind::Folder && !is_hidden
    });
    rank_visited(folders.map(|one| (one.path, one.time)).collect(), SystemTime::now())
}

fn target(text: &str, here: Option<&Path>) -> Target {
    let text = text.trim_matches(|letter: char| letter.is_whitespace() || letter == '"' || letter == '\u{202A}');
    let text = with_values(text, &Places::variable);
    if text.get(..6).is_some_and(|start| start.eq_ignore_ascii_case("shell:")) || text.starts_with("::{") {
        return match shell::special_place(&text) {
            Some(Special::Folder(folder)) => Target::Folder(folder),
            Some(Special::Other) => Target::Explorer(text.into()),
            None => Target::Gone,
        };
    }
    if text.starts_with('/') && !text.starts_with("//") {
        return network::linux_path(&text).map_or(Target::NotAPlace, |path| found(&path));
    }
    let network = text.replace('/', r"\");
    if let Some(computer) = network.strip_prefix(r"\\").map(|rest| rest.trim_end_matches('\\'))
        && !computer.is_empty()
        && !computer.starts_with(['?', '.'])
        && !computer.contains('\\')
    {
        // A whole PC has no folder of its own.
        return Target::Explorer(network.into());
    }
    let path = typed_path(&text).or_else(|| typed_path(&here?.join(&text).to_string_lossy()));
    path.filter(|_| !text.is_empty()).map_or(Target::NotAPlace, |path| found(&path))
}

fn found(path: &Path) -> Target {
    match find(path) {
        Found::Folder => Target::Folder(path.to_owned()),
        Found::File => Target::File(path.to_owned()),
        Found::Gone { .. } => Target::Gone,
    }
}

fn plain(name: String, text: String) -> Offered {
    Offered { name, text, is_folder: true }
}

fn folder_offer(folder: PathBuf) -> Offered {
    let name = folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    Offered { name, text: format!(r"{}\", folder.to_string_lossy().trim_end_matches('\\')), is_folder: true }
}

/// Files and folders of the open folder. The box gets only the name, as it was typed.
fn names_in(folder: &Path, show_hidden: bool, stopped: &dyn Fn() -> bool) -> Vec<Offered> {
    let Ok(entries) = long_path(folder).map_err(drop).and_then(|folder| fs::read_dir(folder).map_err(drop)) else {
        return Vec::new();
    };
    let shown = entries.take_while(|_| !stopped()).flatten().filter_map(|entry| {
        use std::os::windows::fs::MetadataExt;
        let data = entry.metadata().ok()?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_shown = show_hidden || data.file_attributes() & 0x2 == 0;
        is_shown.then(|| Offered { text: name.clone(), name, is_folder: data.is_dir() })
    });
    let mut names: Vec<Offered> = shown.take(MOST_NAMES).collect();
    names.sort_by_cached_key(|one| (!one.is_folder, one.name.to_lowercase()));
    names
}

/// Only names that hold a folder's path. The disk is not asked.
fn variables(all: impl Iterator<Item = (String, String)>) -> Vec<Offered> {
    let mut names: Vec<String> =
        all.filter(|(_, value)| !value.contains(';') && typed_path(value).is_some()).map(|(name, _)| name).collect();
    names.sort_by_key(|name| name.to_lowercase());
    names.into_iter().map(|name| plain(format!("%{name}%"), format!(r"%{name}%\"))).collect()
}

fn computers(visited: &[ItemPath]) -> Vec<Offered> {
    let linux = network::linux_systems().into_iter().map(|name| format!(r"\\wsl.localhost\{name}"));
    let seen = visited.iter().filter_map(|path| {
        let path = path.to_str()?.strip_prefix(r"\\")?.to_owned();
        let name = path.split('\\').next().filter(|name| !name.is_empty() && !name.starts_with(['?', '.']))?;
        (!is_linux(name)).then(|| format!(r"\\{name}"))
    });
    let mapped = network::mapped_computers().into_iter().map(|name| format!(r"\\{name}"));
    let mut names: Vec<String> = mapped.chain(seen).chain(linux).collect();
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup_by(|one, other| one.eq_ignore_ascii_case(other));
    names.into_iter().map(|name| plain(name.clone(), format!(r"{name}\"))).collect()
}

/// `folder` is as Linux writes it, and so are the suggestions.
fn linux(folder: &str, show_hidden: bool) -> Vec<Offered> {
    let Some(Ok(load)) = network::linux_path(folder).map(|path| Drives.folders_in(path, show_hidden)) else {
        return Vec::new();
    };
    let Some(Ok(inside)) = load.next_blocking() else { return Vec::new() };
    let names = inside.folders.iter().filter_map(|path| path.file_name());
    names
        .map(|name| name.to_string_lossy().into_owned())
        .map(|name| plain(name.clone(), format!("{folder}{name}/")))
        .collect()
}

#[cfg(test)]
#[path = "../tests/unit/places.rs"]
mod tests;
