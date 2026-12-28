//! What can go without being missed: temporary files, caches and old downloads. It is only listed here.

use std::{
    env,
    fs::{self, Metadata},
    io,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use backend_core::logs::{Job, events};
use backend_system::{
    apps::{MyFolder, my_folder},
    folders::long_path,
};

use crate::{Running, drives::Drives};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// A program may still need a temporary file that is younger.
const TEMPORARY: Duration = Duration::from_secs(7 * DAY.as_secs());
const OLD: Duration = Duration::from_secs(90 * DAY.as_secs());
/// The largest of each kind. The next look shows the rest.
const MOST: usize = 500;
/// Below the user's local app data. The programs fill them again when they need to.
const CACHES: [&str; 8] = [
    r"Google\Chrome\User Data\Default\Cache",
    r"Microsoft\Edge\User Data\Default\Cache",
    r"BraveSoftware\Brave-Browser\User Data\Default\Cache",
    r"NVIDIA\DXCache",
    r"pip\Cache",
    "CrashDumps",
    "D3DSCache",
    "npm-cache",
];
const CLOUD_ONLY: u32 = 0x0040_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Temporary,
    Cache,
    OldDownload,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leftover {
    pub kind: Kind,
    pub path: PathBuf,
    /// What to delete for it. Of a cache that is what is inside, because programs expect the folder.
    pub items: Vec<PathBuf>,
    pub bytes: u64,
}

/// Where to look. Tests have their own folders.
struct Where {
    temporary: Option<PathBuf>,
    local: Option<PathBuf>,
    downloads: Option<PathBuf>,
}

impl Drives {
    /// Sends the leftovers of each kind, the largest first. It has looked at everything when it ends.
    pub fn leftovers(&self) -> io::Result<Running<Vec<Leftover>>> {
        Running::start("leftovers", |events, cancel| {
            let job = Job::start(events::SPACE_LEFTOVERS);
            let places = Where {
                temporary: env::var_os("TEMP").map(PathBuf::from),
                local: env::var_os("LOCALAPPDATA").map(PathBuf::from),
                downloads: my_folder(MyFolder::Downloads),
            };
            let mut count = 0;
            for kind in [Kind::Temporary, Kind::Cache, Kind::OldDownload] {
                let found = find(kind, &places, SystemTime::now(), &|| cancel.is_stopped());
                count += found.len();
                // Dropping the job logs that it was cancelled.
                if cancel.is_stopped() || !events.send(found) {
                    return;
                }
            }
            job.done(Some(count as u64));
        })
    }
}

fn find(kind: Kind, places: &Where, now: SystemTime, stopped: &dyn Fn() -> bool) -> Vec<Leftover> {
    let mut found = match kind {
        Kind::Temporary => older(kind, places.temporary.as_deref(), now, TEMPORARY, stopped),
        Kind::OldDownload => older(kind, places.downloads.as_deref(), now, OLD, stopped),
        Kind::Cache => caches(places.local.as_deref(), stopped),
    };
    found.sort_by(|one, other| other.bytes.cmp(&one.bytes).then_with(|| one.path.cmp(&other.path)));
    found.truncate(MOST);
    found
}

/// What is in `folder` and was not touched for `age`, neither itself nor anything in it.
fn older(
    kind: Kind,
    folder: Option<&Path>,
    now: SystemTime,
    age: Duration,
    stopped: &dyn Fn() -> bool,
) -> Vec<Leftover> {
    let is_old = |weight: &Weight| now.duration_since(weight.newest).is_ok_and(|since| since > age);
    inside(folder)
        .filter(|_| !stopped())
        .filter_map(|(path, data)| Some((weigh(&path, &data, stopped)?, path)))
        .filter(|(weight, _)| is_old(weight))
        .map(|(weight, path)| Leftover { kind, items: vec![path.clone()], path, bytes: weight.bytes })
        .collect()
}

fn caches(local: Option<&Path>, stopped: &dyn Fn() -> bool) -> Vec<Leftover> {
    let Some(local) = local else { return Vec::new() };
    let cache = |below: &&str| {
        let path = local.join(below);
        let (mut items, mut bytes) = (Vec::new(), 0);
        for (item, data) in inside(Some(&path)) {
            bytes += weigh(&item, &data, stopped)?.bytes;
            items.push(item);
        }
        (bytes > 0).then_some(Leftover { kind: Kind::Cache, path, items, bytes })
    };
    CACHES.iter().filter_map(cache).collect()
}

struct Weight {
    bytes: u64,
    newest: SystemTime,
}

/// `None` when something in it cannot be read, is only in the cloud, or when `stopped` said so. Links are not followed.
fn weigh(path: &Path, data: &Metadata, stopped: &dyn Fn() -> bool) -> Option<Weight> {
    let mut weight = Weight { bytes: 0, newest: SystemTime::UNIX_EPOCH };
    let mut waiting = vec![(path.to_owned(), data.clone())];
    while let Some((path, data)) = waiting.pop() {
        if stopped() || data.file_attributes() & CLOUD_ONLY != 0 {
            return None;
        }
        let created = data.created().unwrap_or(SystemTime::UNIX_EPOCH);
        weight.newest = weight.newest.max(data.modified().ok()?).max(created);
        if !data.is_dir() {
            weight.bytes += data.len();
            continue;
        }
        for entry in fs::read_dir(long_path(&path).ok()?).ok()? {
            let entry = entry.ok()?;
            waiting.push((entry.path(), entry.metadata().ok()?));
        }
    }
    Some(weight)
}

/// What is directly in a folder, and nothing when it is gone or closed.
fn inside(folder: Option<&Path>) -> impl Iterator<Item = (PathBuf, Metadata)> {
    let entries = folder.and_then(|folder| fs::read_dir(long_path(folder).ok()?).ok()).into_iter().flatten();
    let folder = folder.map(Path::to_path_buf).unwrap_or_default();
    entries.filter_map(move |entry| {
        let entry = entry.ok()?;
        // Settings of the folder itself, such as its picture.
        let is_own = entry.file_name().eq_ignore_ascii_case("desktop.ini");
        (!is_own).then(|| Some((folder.join(entry.file_name()), entry.metadata().ok()?)))?
    })
}

#[cfg(test)]
#[path = "../tests/unit/leftovers.rs"]
mod tests;
