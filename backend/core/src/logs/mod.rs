//! Writes one line of JSON per event, on its own thread, to a local file.
//!
//! Private data cannot be logged by mistake: a line holds only numbers and text
//! that is written in our source code (`&'static str`).

pub mod events;
mod file;
mod time;

use std::{
    fmt::Write as _,
    io,
    path::Path,
    sync::{
        OnceLock,
        atomic::{AtomicU64, Ordering},
        mpsc::{Receiver, SyncSender, sync_channel},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

/// Lines waiting to be written. When full, new lines are dropped so callers never wait.
const WAITING_LINES: usize = 16_384;

static LOG: OnceLock<SyncSender<Message>> = OnceLock::new();
static NEXT_JOB: AtomicU64 = AtomicU64::new(1);

enum Message {
    Line(Line),
    Flush(SyncSender<()>),
}

struct Line {
    time: SystemTime,
    level: &'static str,
    event: &'static str,
    ending: &'static str,
    job: Option<u64>,
    ms: Option<u64>,
    count: Option<u64>,
    code: Option<&'static str>,
}

/// Starts logging to `folder` under `program`, such as "app" or "sharing".
///
/// Without this call, or when the folder cannot be written, the app runs without logs.
pub fn start_logging(folder: &Path, program: &str) -> io::Result<()> {
    let mut file = file::LogFile::open(folder, program)?;
    let (sender, lines) = sync_channel(WAITING_LINES);
    if LOG.set(sender).is_ok() {
        thread::Builder::new().name("logs".into()).spawn(move || write_lines(&mut file, &lines))?;
        note(events::APP_LOG_READY);
    }
    Ok(())
}

/// Waits until every line so far is in the file, or `limit` has passed.
pub fn flush(limit: Duration) {
    let (done, wait) = sync_channel(1);
    if LOG.get().is_some_and(|log| log.try_send(Message::Flush(done)).is_ok()) {
        // A timeout only means the last lines may be missing. The app still closes.
        let _ = wait.recv_timeout(limit);
    }
}

/// Logs a single moment that is not a job, such as "app.ready".
pub fn note(event: &'static str) {
    send(Line { event, ..Line::new() });
}

/// One action, from its start line to exactly one ending line.
///
/// Dropping a job without ending it logs `.cancelled`.
#[derive(Debug)]
pub struct Job {
    event: &'static str,
    id: u64,
    started: Instant,
    ended: bool,
}

impl Job {
    /// Logs `<event>.start`.
    pub fn start(event: &'static str) -> Self {
        // The process number keeps jobs of the app and its plugins apart.
        let process = u64::from(std::process::id() & 0x001F_FFFF) << 32;
        let job = Self {
            event,
            id: process | NEXT_JOB.fetch_add(1, Ordering::Relaxed),
            started: Instant::now(),
            ended: false,
        };
        send(Line { event, ending: ".start", job: Some(job.id), ..Line::new() });
        job
    }

    /// Logs a named moment inside the job, such as ".first_rows".
    pub fn step(&self, name: &'static str, count: Option<u64>) {
        self.line("info", name, count, None);
    }

    /// Ends the job well.
    pub fn done(mut self, count: Option<u64>) {
        self.ended = true;
        self.line("info", ".done", count, None);
    }

    /// Ends the job with a short fixed reason, such as "access_denied".
    pub fn failed(mut self, code: &'static str) {
        self.ended = true;
        self.line("error", ".failed", None, Some(code));
    }

    fn line(&self, level: &'static str, ending: &'static str, count: Option<u64>, code: Option<&'static str>) {
        let ms = u64::try_from(self.started.elapsed().as_millis()).ok();
        send(Line { level, event: self.event, ending, job: Some(self.id), ms, count, code, ..Line::new() });
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        if !self.ended {
            self.line("info", ".cancelled", None, None);
        }
    }
}

impl Line {
    fn new() -> Self {
        Self {
            time: SystemTime::now(),
            level: "info",
            event: "",
            ending: "",
            job: None,
            ms: None,
            count: None,
            code: None,
        }
    }

    fn write(&self, out: &mut String) {
        out.push_str("{\"time\":\"");
        time::write_utc(self.time, out);
        // Writing to a String cannot fail, and fixed text needs no escaping.
        let _ = write!(out, "\",\"level\":\"{}\",\"event\":\"{}{}\"", self.level, self.event, self.ending);
        for (name, value) in [("job", self.job), ("ms", self.ms), ("count", self.count)] {
            if let Some(value) = value {
                let _ = write!(out, ",\"{name}\":{value}");
            }
        }
        if let Some(code) = self.code {
            let _ = write!(out, ",\"code\":\"{code}\"");
        }
        out.push_str("}\n");
    }
}

fn send(line: Line) {
    if let Some(log) = LOG.get() {
        // Full means thousands of lines are waiting. Losing one is better than a frozen window.
        let _ = log.try_send(Message::Line(line));
    }
}

fn write_lines(file: &mut file::LogFile, messages: &Receiver<Message>) {
    let mut text = String::new();
    while let Ok(first) = messages.recv() {
        let mut waiting = Vec::new();
        text.clear();
        for message in std::iter::once(first).chain(messages.try_iter().take(WAITING_LINES)) {
            match message {
                Message::Line(line) => line.write(&mut text),
                Message::Flush(done) => waiting.push(done),
            }
        }
        file.append(&text);
        for done in waiting {
            // The caller may have stopped waiting.
            let _ = done.send(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_valid_json_with_only_the_fields_that_are_set() {
        let mut text = String::new();
        let line = Line {
            time: SystemTime::UNIX_EPOCH,
            event: "folder.open",
            ending: ".done",
            job: Some(7),
            ms: Some(27),
            ..Line::new()
        };
        line.write(&mut text);
        assert_eq!(
            text,
            "{\"time\":\"1970-01-01T00:00:00.000Z\",\"level\":\"info\",\"event\":\"folder.open.done\",\"job\":7,\"ms\":27}\n"
        );
    }
}
