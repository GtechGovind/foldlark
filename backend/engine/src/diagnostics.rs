//! What went wrong, for a user who wants to show it to somebody. Nothing leaves the PC by itself.

use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

use backend_core::logs::{Job, crash, events::DIAGNOSTICS_EXPORT};

use crate::{Running, Shared};

/// How much of the newest log is in a report. This is several days of use.
const MOST_LOG: u64 = 2 << 20;
/// A crash report is far smaller. Anything else is not from us.
const MOST_CRASH: u64 = 64 << 10;

#[derive(Clone)]
pub struct Diagnostics {
    logs: Arc<Path>,
}

/// Everything that would be saved, line by line and nothing else.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub lines: Arc<Vec<String>>,
    pub crashes: usize,
}

impl Diagnostics {
    pub(crate) fn new(shared: &Shared) -> Self {
        Self { logs: shared.data.join("logs").into() }
    }

    /// Puts the report together. Sends one answer, or a short reason.
    pub fn look(&self) -> io::Result<Running<Result<Report, &'static str>>> {
        let logs = self.logs.clone();
        Running::start("diagnostics", move |events, _| {
            events.send(collect(&logs).map_err(code));
        })
    }

    /// Saves exactly what the user has seen.
    pub fn save(&self, report: Report, file: PathBuf) -> io::Result<Running<Result<(), &'static str>>> {
        Running::start("diagnostics", move |events, _| {
            let job = Job::start(DIAGNOSTICS_EXPORT);
            let result = write(&report, &file).map_err(code);
            match result {
                Ok(()) => job.done(Some(report.lines.len() as u64)),
                Err(code) => job.failed(code),
            }
            events.send(result);
        })
    }
}

/// Starts a report for crashes of this run, and says whether the last run ended with one.
pub fn watch_crashes(logs: &Path) -> bool {
    backend_system::shell::watch_crashes(logs, env!("CARGO_PKG_VERSION"));
    // A folder that cannot be read has nothing to tell.
    crash::found(logs).unwrap_or(false)
}

fn collect(logs: &Path) -> io::Result<Report> {
    let mut lines = vec![format!("Undofold {}", env!("CARGO_PKG_VERSION"))];
    let reports = crash::reports(logs)?;
    for path in &reports {
        let mut text = String::new();
        File::open(path)?.take(MOST_CRASH).read_to_string(&mut text)?;
        lines.push(String::new());
        lines.extend(path.file_stem().map(|name| name.to_string_lossy().into_owned()));
        lines.extend(text.lines().map(String::from));
    }
    lines.push(String::new());
    // The one before is there when the newest has just begun.
    let mut room = MOST_LOG;
    let mut parts = Vec::new();
    for name in ["app.log", "app.1.log"] {
        let part = end_of(&logs.join(name), room)?;
        room = room.saturating_sub(part.len() as u64);
        parts.push(part);
    }
    lines.extend(parts.iter().rev().flat_map(|part| part.lines()).map(String::from));
    Ok(Report { lines: Arc::new(lines), crashes: reports.len() })
}

/// The last whole lines of a file, up to `most` bytes. Nothing when there is no such file.
fn end_of(path: &Path, most: u64) -> io::Result<String> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(String::new()),
        Err(error) => return Err(error),
    };
    let size = file.metadata()?.len();
    let start = size.saturating_sub(most);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(most).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    if start == 0 {
        return Ok(text.into_owned());
    }
    Ok(text.split_once('\n').map_or_else(String::new, |(_, whole)| whole.into()))
}

fn write(report: &Report, file: &Path) -> io::Result<()> {
    let mut text = report.lines.join("\r\n");
    text.push_str("\r\n");
    let mut file = File::create(file)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

fn code(error: io::Error) -> &'static str {
    match error.kind() {
        io::ErrorKind::PermissionDenied => "access_denied",
        io::ErrorKind::StorageFull => "disk_full",
        io::ErrorKind::NotFound => "not_found",
        _ => "failed",
    }
}

#[cfg(test)]
#[path = "../tests/unit/diagnostics.rs"]
mod tests;
