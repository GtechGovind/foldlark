//! New downloads for Home: what came lately, from where, and where it could go.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use backend_core::logs::{Job, events};
use backend_system::{
    apps::{MyFolder, my_folder},
    folders::{Notice, Woken, long_path},
    security::origin,
};

use crate::{Running, home::Home};

/// Older ones are no news.
const NEW: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const MOST: usize = 4;
/// A running download changes all the time. Looking this often is enough to follow it.
const REST: Duration = Duration::from_millis(700);
/// Browsers add these while a file is not complete.
const RUNNING: [&str; 6] = ["crdownload", "part", "partial", "download", "opdownload", "tmp"];
const HIDDEN: u32 = 0x2;
const CLOUD_ONLY: u32 = 0x0040_0000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Download {
    /// For a running one, the unfinished file.
    pub path: PathBuf,
    /// Without the ending of an unfinished file.
    pub name: String,
    pub size: u64,
    pub came: SystemTime,
    /// Such as "example.com".
    pub site: Option<String>,
    pub is_running: bool,
    /// The folder for this kind of file. `None` when there is none, and while it is running.
    pub to: Option<PathBuf>,
}

impl Home {
    /// Sends the newest downloads, and again when they change. Sends nothing without a Downloads folder.
    pub fn downloads(&self) -> io::Result<Running<Vec<Download>>> {
        Running::start("shelf", |events, cancel| {
            let Some(folder) = my_folder(MyFolder::Downloads) else { return };
            let Ok(stop) = cancel.signal() else { return };
            let notice = Notice::of_files(&folder);
            let mut last = None;
            let mut job = Some(Job::start(events::HOME_SHELF));
            loop {
                let started = Instant::now();
                match read(&folder, SystemTime::now(), &|kind| my_folder(kind)) {
                    Ok(downloads) => {
                        if let Some(job) = job.take() {
                            job.done(Some(downloads.len() as u64));
                        }
                        if last.as_ref() != Some(&downloads) {
                            last = Some(downloads.clone());
                            if !events.send(downloads) {
                                return;
                            }
                        }
                    }
                    Err(error) => {
                        if let Some(job) = job.take() {
                            job.failed(if error.kind() == io::ErrorKind::NotFound { "not_found" } else { "failed" });
                        }
                    }
                }
                // Without news from Windows the list stays as it was when Home opened.
                let Ok(notice) = &notice else { return };
                if notice.wait(&stop, None) == Woken::Stopped || stop.wait(REST.max(started.elapsed() * 20)) {
                    return;
                }
            }
        })
    }
}

fn read(folder: &Path, now: SystemTime, place: &dyn Fn(MyFolder) -> Option<PathBuf>) -> io::Result<Vec<Download>> {
    use std::os::windows::fs::MetadataExt;
    let long = long_path(folder).map_err(|_| io::Error::from(io::ErrorKind::NotFound))?;
    let mut found = Vec::new();
    for entry in fs::read_dir(long)? {
        let entry = entry?;
        // Windows gives these together with the name.
        let Ok(data) = entry.metadata() else { continue };
        if !data.is_file() || data.file_attributes() & HIDDEN != 0 {
            continue;
        }
        let came = data.created().or_else(|_| data.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
        // A clock that was set back must not hide a new file.
        if now.duration_since(came).is_ok_and(|age| age > NEW) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        found.push((name, data.len(), came, data.file_attributes() & CLOUD_ONLY != 0));
    }
    // Firefox makes the final name at once and fills a second file beside it.
    let unfinished: Vec<String> = found.iter().filter_map(|(name, ..)| Some(whole_name(name)?.to_owned())).collect();
    found.retain(|(name, ..)| !unfinished.contains(name));
    found.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    found.truncate(MOST);
    let download = |(name, size, came, cloud_only): (String, u64, SystemTime, bool)| {
        let path = folder.join(&name);
        let whole = whole_name(&name).map(ToOwned::to_owned);
        let is_running = whole.is_some() || !cloud_only && is_being_written(&path);
        let to = kind_folder(&name).filter(|_| !is_running).and_then(place);
        let site = if cloud_only { None } else { origin(&path).ok().flatten().and_then(|origin| origin.site()) };
        Download { name: whole.unwrap_or(name), size, came, site, is_running, to: to.filter(|to| to != folder), path }
    };
    Ok(found.into_iter().map(download).collect())
}

/// The name an unfinished file will have. `None` for a finished one.
fn whole_name(name: &str) -> Option<&str> {
    let (whole, ending) = name.rsplit_once('.')?;
    RUNNING.iter().any(|own| ending.eq_ignore_ascii_case(own)).then_some(whole).filter(|whole| !whole.is_empty())
}

/// Whether another program has it open to write. Only opens it, and never reads what is inside.
fn is_being_written(path: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    const READ_AND_DELETE: u32 = 1 | 4;
    const SHARING_VIOLATION: i32 = 32;
    let Ok(path) = long_path(path) else { return false };
    let opened = fs::OpenOptions::new().read(true).share_mode(READ_AND_DELETE).open(path);
    opened.is_err_and(|error| error.raw_os_error() == Some(SHARING_VIOLATION))
}

/// Which of the user's folders is for files with this ending.
fn kind_folder(name: &str) -> Option<MyFolder> {
    const KINDS: [(MyFolder, &[&str]); 4] = [
        (MyFolder::Pictures, &["jpg", "jpeg", "png", "gif", "webp", "svg", "bmp", "tif", "tiff", "heic", "avif"]),
        (MyFolder::Music, &["mp3", "wav", "flac", "ogg", "m4a", "aac", "wma"]),
        (MyFolder::Videos, &["mp4", "mkv", "mov", "avi", "webm", "wmv", "m4v"]),
        (
            MyFolder::Documents,
            &[
                "pdf", "doc", "docx", "odt", "rtf", "txt", "md", "xls", "xlsx", "ods", "csv", "ppt", "pptx", "odp",
                "epub",
            ],
        ),
    ];
    let ending = name.rsplit_once('.')?.1;
    KINDS.iter().find(|(_, own)| own.iter().any(|own| own.eq_ignore_ascii_case(ending))).map(|(kind, _)| *kind)
}

#[cfg(test)]
#[path = "../tests/unit/shelf.rs"]
mod tests;
