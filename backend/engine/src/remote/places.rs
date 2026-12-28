//! What is on servers, for every part of the engine that works with paths.
//!
//! A path such as `\\.\@Office\file` names a server only by what the user calls it. So the engine keeps what it
//! needs to find the server here, once for the whole program.

use std::{
    path::Path,
    sync::{Arc, Mutex, PoisonError, Weak},
    time::Duration,
};

use backend_core::{
    items::{Item, ItemKind, ItemPath},
    navigation::{is_remote, split_remote},
    operations::Stamp,
    settings::Server,
};
use backend_system::{
    drives::{linux_path, linux_systems},
    operations::OperationError,
};
use plugin_api::{
    PluginError, Wish,
    remote::{Answer, Entry, Part, Question, codes},
};

use super::{Inner, Remote};

/// The plugin says every second that it works. This long means that it hangs.
const SILENCE: Duration = Duration::from_secs(30);
/// The settings know no server of this name.
const UNKNOWN: OperationError = OperationError::Remote("unknown_server");

/// One in the app. Tests have more, each with servers of other names. Those that ended keep no file open.
static ALL: Mutex<Vec<Weak<Inner>>> = Mutex::new(Vec::new());

pub fn register(remote: &Remote) {
    let mut all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
    all.retain(|other| other.strong_count() > 0);
    all.push(Arc::downgrade(&remote.0));
}

/// Who can answer for a path, which server it is on, and where on it.
pub struct Spot {
    pub remote: Remote,
    pub server: Server,
    pub inside: String,
}

pub fn spot(path: &Path) -> Result<Spot, OperationError> {
    let (name, inside) = split_remote(path).ok_or(OperationError::BadName)?;
    let all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
    let mut living = all.iter().filter_map(Weak::upgrade).map(Remote);
    let found = living.find_map(|remote| Some((remote.server(&name)?, remote)));
    let (server, remote) = found.ok_or(UNKNOWN)?;
    Ok(Spot { remote, server, inside })
}

pub fn ask(
    remote: &Remote,
    question: &Question,
    stopped: &dyn Fn() -> bool,
    on_part: &mut dyn FnMut(Part),
) -> Result<Answer, OperationError> {
    ask_resting(remote, question, &|| Wish::stop_if(stopped()), on_part)
}

/// Like [`ask`], for long work that can also stand still for a while.
pub fn ask_resting(
    remote: &Remote,
    question: &Question,
    wish: &dyn Fn() -> Wish,
    on_part: &mut dyn FnMut(Part),
) -> Result<Answer, OperationError> {
    remote.plugin.call_resting(question, SILENCE, wish, on_part).map_err(|error| match error {
        PluginError::Failed(code) => reason(&code),
        PluginError::Stopped => OperationError::Cancelled,
        PluginError::Missing | PluginError::OtherVersion => OperationError::Remote("no_remote_part"),
        PluginError::TooSlow | PluginError::Broken | PluginError::GaveUp => OperationError::Remote("remote_part_ended"),
    })
}

/// What a server or the way to it said, as the reason that files on this PC have too when there is one.
pub fn reason(code: &str) -> OperationError {
    match codes::known(code) {
        "access_denied" => OperationError::AccessDenied,
        "already_exists" => OperationError::AlreadyExists,
        "bad_name" => OperationError::BadName,
        "cancelled" => OperationError::Cancelled,
        "disk_full" => OperationError::DiskFull,
        "drive_gone" => OperationError::DriveGone,
        "failed" => OperationError::Failed,
        "in_use" => OperationError::InUse,
        "into_itself" => OperationError::IntoItself,
        "not_found" => OperationError::NotFound,
        "path_too_long" => OperationError::PathTooLong,
        "read_only_drive" => OperationError::ReadOnlyDrive,
        other => OperationError::Remote(other),
    }
}

/// Whether every other item on this server would end the same way.
pub fn is_about_server(reason: OperationError) -> bool {
    matches!(reason, OperationError::Remote(code)
        if codes::is_about_server(code) || matches!(code, "unknown_server" | "no_remote_part" | "remote_part_ended"))
}

/// Everything directly inside `folder`, in parts as it arrives.
pub fn list(
    folder: &Path,
    stopped: &dyn Fn() -> bool,
    on_batch: &mut dyn FnMut(Vec<Entry>),
) -> Result<(), OperationError> {
    let Spot { remote, server, inside } = spot(folder)?;
    let mut take = |part| {
        if let Part::Items(entries) = part {
            // The program is not trusted to keep its word about names, and a wrong one would lead elsewhere.
            on_batch(entries.into_iter().filter(|entry| is_name(&entry.name)).collect());
        }
    };
    ask(&remote, &Question::List { server, folder: inside }, stopped, &mut take).map(drop)
}

/// All of `folder` at once.
pub fn entries(folder: &Path) -> Result<Vec<Entry>, OperationError> {
    let mut all = Vec::new();
    list(folder, &|| false, &mut |entries| all.extend(entries))?;
    Ok(all)
}

pub fn look(path: &Path) -> Result<Option<Entry>, OperationError> {
    let Spot { remote, server, inside } = spot(path)?;
    match ask(&remote, &Question::Look { server, path: inside }, &|| false, &mut |_| {})? {
        Answer::Look(entry) => Ok(entry),
        _ => Err(OperationError::Failed),
    }
}

/// Whether a folder is there, on a server or on this PC.
pub fn is_folder(path: &Path) -> bool {
    if is_remote(path) {
        return look(path).is_ok_and(|entry| entry.is_some_and(|entry| entry.kind == ItemKind::Folder));
    }
    path.is_dir()
}

/// Whether nobody may ask about `path` only to show something, because that would sign in to a server or start a
/// Linux system. `Some(false)` when the server or system is not there any more.
pub fn is_known(path: &Path) -> Option<bool> {
    if is_remote(path) {
        return Some(spot(path).is_ok());
    }
    let (system, _) = linux_path(path)?;
    Some(linux_systems().iter().any(|known| known.eq_ignore_ascii_case(&system)))
}

/// How many items there are with everything inside, and their bytes.
pub fn count(items: &[ItemPath], stopped: &dyn Fn() -> bool) -> Result<(u64, u64), OperationError> {
    let (mut all_items, mut all_bytes) = (0, 0);
    for path in items {
        let Spot { remote, server, inside } = spot(path)?;
        match ask(&remote, &Question::Count { server, paths: vec![inside] }, stopped, &mut |_| {})? {
            Answer::Count { items, bytes } => (all_items, all_bytes) = (all_items + items, all_bytes + bytes),
            _ => return Err(OperationError::Failed),
        }
    }
    Ok((all_items, all_bytes))
}

fn is_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(['/', '\\', ':', '\0'])
}

/// The folder itself is only known to be one. What is inside would take a question for each folder.
pub fn stamp(entry: &Entry) -> Stamp {
    match own_kind(entry) {
        ItemKind::Folder => Stamp { kind: ItemKind::Folder, size: 0, modified: None },
        ItemKind::File => Stamp { kind: ItemKind::File, size: entry.size, modified: entry.modified },
    }
}

/// Links are one small item, and nothing behind them may be touched.
fn own_kind(entry: &Entry) -> ItemKind {
    if entry.is_link { ItemKind::File } else { entry.kind }
}

pub fn item(entry: Entry) -> Item {
    Item {
        // As it is usual on servers.
        hidden: entry.name.starts_with('.'),
        size: if entry.kind == ItemKind::Folder { 0 } else { entry.size },
        name: entry.name,
        kind: entry.kind,
        modified: entry.modified,
        system: false,
        cloud_only: false,
    }
}
