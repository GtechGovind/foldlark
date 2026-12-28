//! Brings the index in line with the disk, behind everything else the PC does.

use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{RecvTimeoutError, SyncSender, sync_channel},
    },
    thread,
    time::{Duration, Instant},
};

use backend_core::{
    logs::{Job, events},
    search::{Build, BuildDone, BuildPart, Touched, WaitsFor, Words, is_within},
};
use backend_index::search_folder;
use backend_system::{
    folders::long_path,
    power::{Processor, is_on_battery},
};
use plugin_api::Reply;
use rusqlite::{ErrorCode, OptionalExtension, params};
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN};

use super::{
    Index,
    rows::{Content, Todo, below, folder_id, known, remove_file, remove_folder, write},
};
use crate::{
    documents::{Documents, is_document},
    places::{look_at, seconds},
    read::{Buffers, Skipped, read_text},
};

/// Longer texts are not put into the index but always read themselves.
const LARGEST: usize = 4 << 20;
/// What was done is saved this often, so little is lost when it is stopped.
const SAVE_EVERY: Duration = Duration::from_secs(2);
const TELL_EVERY: Duration = Duration::from_millis(500);
/// A busy PC gets this long to calm down before the work is put off.
const PATIENCE: Duration = Duration::from_secs(5);
/// Threads that read files. More would be felt.
const READERS: usize = 2;

/// Only one at a time writes the index.
#[derive(Default)]
pub struct Building(Mutex<()>);

/// Why it ended early.
enum End {
    Stopped,
    Wait(WaitsFor),
    Failed(rusqlite::Error),
}

impl From<rusqlite::Error> for End {
    fn from(error: rusqlite::Error) -> Self {
        Self::Failed(error)
    }
}

pub fn build(ask: &Build, data: &Path, building: &Building, reply: &Reply) -> Result<BuildDone, &'static str> {
    let _one = building.0.lock().unwrap_or_else(PoisonError::into_inner);
    let job = Job::start(events::TEXT_INDEX_BUILD);
    let mut work = match Index::open_to_write(data) {
        Ok(index) => Work { index, data, reply, processor: Processor::new() },
        Err(_) => {
            job.failed("no_index");
            return Err("no_index");
        }
    };
    let waits_for = match work.run(ask) {
        Ok(()) => None,
        Err(End::Wait(reason)) => Some(reason),
        // Dropping the job logs that it was cancelled.
        Err(End::Stopped) => return Err("stopped"),
        Err(End::Failed(error)) => {
            drop(work);
            if matches!(error.sqlite_error_code(), Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)) {
                // The next one begins anew.
                super::remove(data);
            }
            job.failed("index_write");
            return Err("index_write");
        }
    };
    let files = work.index.count().map_err(|_| "index_read")?;
    job.done(Some(files));
    Ok(BuildDone { files, waits_for })
}

struct Work<'a> {
    index: Index,
    data: &'a Path,
    reply: &'a Reply,
    processor: Processor,
}

impl Work<'_> {
    fn run(&mut self, ask: &Build) -> Result<(), End> {
        self.may_go_on()?;
        self.leave_only(&ask.folders)?;
        let mut todo = Vec::new();
        match &ask.changed {
            None => ask.folders.iter().try_for_each(|folder| self.compare(folder, &mut todo))?,
            Some(changed) => changed
                .iter()
                .filter(|touched| ask.folders.iter().any(|folder| is_within(&touched.path, folder)))
                .try_for_each(|touched| self.look_again(touched, &mut todo))?,
        }
        self.read(todo)
    }

    fn may_go_on(&mut self) -> Result<(), End> {
        let started = Instant::now();
        loop {
            if self.reply.is_cancelled() {
                return Err(End::Stopped);
            }
            if is_on_battery() {
                return Err(End::Wait(WaitsFor::Power));
            }
            if !self.processor.is_busy() {
                return Ok(());
            }
            if started.elapsed() > PATIENCE {
                return Err(End::Wait(WaitsFor::Quiet));
            }
            thread::sleep(Duration::from_millis(100));
        }
    }

    /// Forgets everything outside the chosen folders.
    fn leave_only(&mut self, folders: &[PathBuf]) -> Result<(), End> {
        let change = self.index.db.transaction()?;
        let all: Vec<(i64, String)> = change
            .prepare("SELECT id, path FROM folders")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?;
        for (id, path) in all {
            if !folders.iter().any(|folder| is_within(Path::new(&path), folder)) {
                remove_folder(&change, id)?;
            }
        }
        Ok(change.commit()?)
    }

    /// Compares names, sizes and dates below `folder` with the index, and lists what must be read.
    fn compare(&mut self, folder: &Path, todo: &mut Vec<Todo>) -> Result<(), End> {
        let Some(files) = Words::parse("type:file") else { return Ok(()) };
        let mut found = Vec::new();
        let reply = self.reply;
        // One that is away keeps what is known about it. It may only be unplugged.
        let Ok(Some(_)) = search_folder(folder, &files, &|| reply.is_cancelled(), &mut |batch| {
            // An odd name cannot be told to the app, so it need not be found.
            found.extend(batch.into_iter().filter(|file| file.path.to_str().is_some()));
        }) else {
            return self.may_go_on();
        };
        let change = self.index.db.transaction()?;
        let (mut ids, mut here) = (HashMap::new(), HashSet::new());
        for file in found {
            let Some(parent) = file.path.parent() else { continue };
            if is_within(parent, self.data) {
                // Our own files change with every search.
                continue;
            }
            let id = match ids.get(parent) {
                Some(id) => *id,
                None => *ids.entry(parent.to_path_buf()).or_insert(folder_id(&change, parent)?),
            };
            if let Some(known) = known(&change, id, &file.item)? {
                here.insert(known.id);
                if known.is_same {
                    continue;
                }
            }
            // One that must be downloaded first is left alone.
            if !file.item.cloud_only {
                let modified = seconds(file.item.modified);
                todo.push(Todo { folder: id, path: file.path, size: file.item.size, modified });
            }
        }
        for id in below(&change, folder)? {
            let all: Vec<i64> = change
                .prepare("SELECT id FROM files WHERE folder = ?1")?
                .query_map([id], |row| row.get(0))?
                .collect::<Result<_, _>>()?;
            for file in all.into_iter().filter(|file| !here.contains(file)) {
                remove_file(&change, file)?;
            }
        }
        Ok(change.commit()?)
    }

    /// One file or folder that is said to have changed.
    fn look_again(&mut self, touched: &Touched, todo: &mut Vec<Todo>) -> Result<(), End> {
        let path = &touched.path;
        let is_ours = is_within(path, self.data);
        let (Some(parent), Some(name), false) =
            (path.parent(), path.file_name().and_then(|name| name.to_str()), is_ours)
        else {
            return Ok(());
        };
        let is_gone = |error: io::Error| error.kind() == io::ErrorKind::NotFound;
        let found = long_path(path).map(fs::symlink_metadata);
        let is_folder = matches!(&found, Ok(Ok(data)) if data.is_dir());
        if is_folder {
            // A folder is also said to be written when something directly inside it changed, which is told by itself.
            return if touched.moved { self.compare(path, todo) } else { Ok(()) };
        }
        let change = self.index.db.transaction()?;
        if let Some(item) = look_at(path) {
            let folder = folder_id(&change, parent)?;
            if !known(&change, folder, &item)?.is_some_and(|known| known.is_same) {
                todo.push(Todo { folder, path: path.clone(), size: item.size, modified: seconds(item.modified) });
            }
        } else if found.is_ok_and(|found| found.is_err_and(is_gone)) {
            for folder in below(&change, path)? {
                remove_folder(&change, folder)?;
            }
            let file = change
                .prepare(
                    "SELECT files.id FROM files JOIN folders ON folders.id = folder WHERE path = ?1 AND name = ?2",
                )?
                .query_row(params![parent.to_str(), name], |row| row.get(0))
                .optional()?;
            file.map_or(Ok(()), |file| remove_file(&change, file))?;
        }
        Ok(change.commit()?)
    }

    /// Reads the files and writes what is in them. Everything up to an early end is kept.
    fn read(&mut self, todo: Vec<Todo>) -> Result<(), End> {
        let todo = Mutex::new(todo.into_iter());
        let documents = Documents::new();
        let is_stopped = AtomicBool::new(false);
        let mut files = self.index.count()?;
        thread::scope(|scope| {
            let (send, contents) = sync_channel(READERS * 2);
            for _ in 0..READERS {
                let send = send.clone();
                scope.spawn(|| read_all(&todo, &documents, &is_stopped, send));
            }
            drop(send);
            let mut is_over = false;
            let mut ended = Ok(());
            let mut told = Instant::now();
            while !is_over && ended.is_ok() {
                let change = self.index.db.transaction()?;
                let started = Instant::now();
                while started.elapsed() < SAVE_EVERY {
                    match contents.recv_timeout(SAVE_EVERY) {
                        Ok((file, content)) => files += u64::from(write(&change, &file, content)?),
                        Err(RecvTimeoutError::Disconnected) => {
                            is_over = true;
                            break;
                        }
                        Err(RecvTimeoutError::Timeout) => {}
                    }
                    if told.elapsed() >= TELL_EVERY {
                        told = Instant::now();
                        // When nobody listens any more, the check below ends it.
                        let _ = self.reply.part(&BuildPart { files });
                    }
                    if self.reply.is_cancelled() {
                        break;
                    }
                }
                change.commit()?;
                if !is_over {
                    ended = self.may_go_on();
                }
            }
            is_stopped.store(true, Relaxed);
            ended
        })
    }
}

/// Reads one file after the other until none is left.
fn read_all(
    todo: &Mutex<std::vec::IntoIter<Todo>>,
    documents: &Documents,
    is_stopped: &AtomicBool,
    contents: SyncSender<(Todo, Content)>,
) {
    // SAFETY: changes this thread only: everything else on this PC goes first. If it fails, it is only faster.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
    let mut buffers = Buffers::default();
    while !is_stopped.load(Relaxed) {
        let Some(file) = todo.lock().unwrap_or_else(PoisonError::into_inner).next() else { return };
        let content = content(&file.path, documents, is_stopped, &mut buffers);
        if contents.send((file, content)).is_err() {
            return;
        }
    }
}

fn content(path: &Path, documents: &Documents, is_stopped: &AtomicBool, buffers: &mut Buffers) -> Content {
    if path.file_name().is_some_and(|name| is_document(&name.to_string_lossy())) {
        return match documents.text(path, &|| is_stopped.load(Relaxed)) {
            Some(text) => Content::Document(text),
            None if is_stopped.load(Relaxed) => Content::Later,
            // Damaged. The rest goes on.
            None => Content::Nothing,
        };
    }
    let mut text = Vec::new();
    let done = read_text(path, buffers, &mut |lines| {
        text.extend_from_slice(lines);
        text.len() > LARGEST
    });
    match done {
        Ok(()) if text.len() > LARGEST => Content::Large,
        Ok(()) => Content::Text(String::from_utf8_lossy(&text).into_owned()),
        Err(Skipped::Closed) => Content::Later,
        Err(Skipped::NotText | Skipped::TooLarge) => Content::Nothing,
    }
}
