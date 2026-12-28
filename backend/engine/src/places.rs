//! What the address bar offers while somebody types, and where the typed text leads.

use std::{
    env, fs, io,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    time::SystemTime,
};

use backend_core::{
    items::{Item, ItemKind, ItemPath},
    logs::{Job, events},
    navigation::{List, Place, is_linux, is_remote, rank_visited, typed_path, with_values},
};
use backend_system::{
    drives::{default_linux_folder, linux_root, linux_systems},
    folders::long_path,
    network,
    shell::{self, Special},
};
pub use backend_system::{folders::PlaceItem, network::CloudRoot};

pub use crate::windows_places::PlaceEvent;
use crate::{
    Cancel, Running, Shared,
    archives::Archives,
    drives::{Found, Inside, find, first_folders_in},
    home::hides,
    remote::places,
    windows_places::known,
};

/// More names than this in one folder are of no use to somebody who types.
const MOST_NAMES: usize = 5_000;
const HIDDEN: u32 = 0x2;

/// Places by their names.
#[derive(Clone)]
pub struct Places {
    shared: Shared,
    archives: Archives,
}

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
    /// A page of ours, such as This PC.
    Page(Place),
    /// A place that only File Explorer can show.
    Explorer(PathBuf),
    Gone,
    NotAPlace,
}

impl Places {
    pub(crate) fn new(shared: &Shared, archives: &Archives) -> Self {
        Self { shared: shared.clone(), archives: archives.clone() }
    }

    /// Everything in a list, once. A slow network folder answers late, so drop the job when the text changes.
    pub fn suggest(&self, list: List, show_hidden: bool) -> io::Result<Running<Vec<Offered>>> {
        let Self { shared, archives } = self.clone();
        Running::start("suggest", move |events, cancel| {
            let job = Job::start(events::NAV_SUGGEST);
            let offered = match list {
                List::Folders(folder) => {
                    folders(&folder, show_hidden, &archives, cancel).into_iter().map(folder_offer).collect()
                }
                List::Here(folder) => names_in(&folder, show_hidden, &archives, cancel),
                List::Variables => variables(env::vars()),
                List::Special => shell::special_names().into_iter().map(|name| plain(name.clone(), name)).collect(),
                List::Computers => computers(&visited(&shared)),
                List::Shares(computer) => network::shares_of(&computer)
                    .into_iter()
                    .map(|share| plain(share.clone(), format!(r"\\{computer}\{share}\")))
                    .collect(),
                List::Linux(folder) => linux(&folder, show_hidden, &archives, cancel),
            };
            if !cancel.is_stopped() {
                job.done(Some(offered.len() as u64));
                events.send(offered);
            }
        })
    }

    /// Finds out where a typed text leads. `here` is the open folder, for a name without a path.
    pub fn find(&self, text: String, here: Option<PathBuf>) -> io::Result<Running<Target>> {
        let archives = self.archives.clone();
        Running::start("find place", move |events, cancel| {
            events.send(target(&text, here.as_deref(), &|path| find(path, &archives, cancel)));
        })
    }

    /// All folders that were opened here or in other apps, the most used first.
    pub fn visited(&self) -> io::Result<Running<Vec<PathBuf>>> {
        let shared = self.shared.clone();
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

/// `look` says what is at a path.
fn target(text: &str, here: Option<&Path>, look: &dyn Fn(&Path) -> Found) -> Target {
    let found = |path: PathBuf| match look(&path) {
        Found::Folder => Target::Folder(path),
        Found::File | Found::Packed => Target::File(path),
        Found::Gone { .. } => Target::Gone,
    };
    let text = text.trim_matches(|letter: char| letter.is_whitespace() || letter == '"' || letter == '\u{202A}');
    let text = with_values(text, &Places::variable);
    if text.get(..6).is_some_and(|start| start.eq_ignore_ascii_case("shell:")) || text.starts_with("::{") {
        if let Some(place) = known(&text) {
            return Target::Page(place);
        }
        return match shell::special_place(&text) {
            Some(Special::Folder(folder)) => Target::Folder(folder),
            Some(Special::Other) => Target::Explorer(text.into()),
            None => Target::Gone,
        };
    }
    if text.starts_with('/') && !text.starts_with("//") {
        return default_linux_folder(&text).map_or(Target::NotAPlace, found);
    }
    let network = text.replace('/', r"\");
    if let Some(computer) = network.strip_prefix(r"\\").map(|rest| rest.trim_end_matches('\\'))
        && !computer.is_empty()
        && !computer.starts_with(['?', '.'])
        && !computer.contains('\\')
    {
        // The folders that a whole PC shares are a list like any other.
        return Target::Folder(format!(r"\\{computer}").into());
    }
    let path = typed_path(&text).or_else(|| typed_path(&here?.join(&text).to_string_lossy()));
    path.filter(|_| !text.is_empty()).map_or(Target::NotAPlace, found)
}

/// A path that is not there yet has nothing to offer.
fn folders(folder: &Path, show_hidden: bool, archives: &Archives, cancel: &Cancel) -> Vec<PathBuf> {
    let inside = first_folders_in(folder, show_hidden, archives, cancel);
    inside.ok().flatten().map_or_else(Vec::new, |Inside { folders, .. }| folders)
}

fn plain(name: String, text: String) -> Offered {
    Offered { name, text, is_folder: true }
}

fn folder_offer(folder: PathBuf) -> Offered {
    let name = folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    Offered { name, text: format!(r"{}\", folder.to_string_lossy().trim_end_matches('\\')), is_folder: true }
}

/// Files and folders of the open folder. The box gets only the name, as it was typed.
fn names_in(folder: &Path, show_hidden: bool, archives: &Archives, cancel: &Cancel) -> Vec<Offered> {
    let stopped = || cancel.is_stopped();
    let offer = |name: String, is_folder| Offered { text: name.clone(), name, is_folder };
    let of_items = |items: Vec<Item>| {
        let shown = items.into_iter().filter(|item| show_hidden || !item.hidden).take(MOST_NAMES);
        shown.map(|item| offer(item.name, item.kind == ItemKind::Folder)).collect()
    };
    let mut names: Vec<Offered> = if archives.split(folder).is_some() {
        archives.list(folder, &stopped).map_or_else(|_| Vec::new(), |(items, _)| of_items(items))
    } else if is_remote(folder) {
        let mut items = Vec::new();
        // What came before a failure is still right.
        let _ = places::list(folder, &stopped, &mut |entries| items.extend(entries.into_iter().map(places::item)));
        of_items(items)
    } else {
        let entries = long_path(folder).ok().and_then(|folder| fs::read_dir(folder).ok());
        let shown = entries.into_iter().flatten().take_while(|_| !stopped()).flatten().filter_map(|entry| {
            let data = entry.metadata().ok()?;
            let is_shown = show_hidden || data.file_attributes() & HIDDEN == 0;
            is_shown.then(|| offer(entry.file_name().to_string_lossy().into_owned(), data.is_dir()))
        });
        shown.take(MOST_NAMES).collect()
    };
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
    let linux = linux_systems().into_iter().map(|name| linux_root(&name).display().to_string());
    let linux = linux.map(|root| root.trim_end_matches('\\').to_owned());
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
fn linux(folder: &str, show_hidden: bool, archives: &Archives, cancel: &Cancel) -> Vec<Offered> {
    let Some(path) = default_linux_folder(folder) else { return Vec::new() };
    let inside = folders(&path, show_hidden, archives, cancel);
    let names = inside.iter().filter_map(|path| path.file_name()).map(|name| name.to_string_lossy().into_owned());
    names.map(|name| plain(name.clone(), format!("{folder}{name}/"))).collect()
}

#[cfg(test)]
#[path = "../tests/unit/places.rs"]
mod tests;
