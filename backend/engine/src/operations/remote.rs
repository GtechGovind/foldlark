//! Steps that have something to do with a server. A plugin does them.

use std::{fs, path::Path};

use backend_core::{
    items::{ItemKind, ItemPath},
    navigation::is_remote,
    operations::Step,
};
use backend_system::{
    folders::long_path,
    operations::{OperationError, Outcome, Progress},
    shell::{self, ShellError},
};
use plugin_api::remote::{self as plugin, End, Part, Question};

use super::{look, work::Worker};
use crate::remote::{
    Remote, Server,
    copies::copy_of,
    places::{Spot, ask_resting, reason, spot},
};

/// Steps in one question. Millions of paths would not fit in one message.
const MOST: usize = 5_000;

/// Whether one of its ends is on a server.
pub fn is_on_server(step: &Step) -> bool {
    step.source().is_some_and(is_remote) || step.target().is_some_and(is_remote)
}

/// The servers of a question, each once.
#[derive(Default)]
struct Servers {
    remote: Option<Remote>,
    list: Vec<Server>,
}

impl Servers {
    fn end(&mut self, path: &Path) -> Result<End, OperationError> {
        if !is_remote(path) {
            return Ok(End::Here(long_path(path).map_err(|_| OperationError::BadName)?));
        }
        let (server, path) = self.there(path)?;
        Ok(End::There { server, path })
    }

    fn there(&mut self, path: &Path) -> Result<(usize, String), OperationError> {
        let Spot { remote, server, inside } = spot(path)?;
        self.remote = Some(remote);
        let at = self.list.iter().position(|known| *known == server).unwrap_or_else(|| {
            self.list.push(server);
            self.list.len() - 1
        });
        Ok((at, inside))
    }

    fn step(&mut self, step: &Step) -> Result<plugin::Step, OperationError> {
        Ok(match step {
            Step::Copy { from, to, replace } => self.copy(from, to, *replace, false)?,
            Step::Move { from, to, replace } => self.copy(from, to, *replace, true)?,
            Step::Rename { from, to } => self.copy(from, to, false, true)?,
            Step::New { path, kind } => {
                let (server, path) = self.there(path)?;
                plugin::Step::New { server, path, kind: *kind }
            }
            Step::Delete { path } => {
                let (server, path) = self.there(path)?;
                plugin::Step::Delete { server, path }
            }
            // Servers have none.
            Step::Recycle { .. } => return Err(OperationError::NoRecycleBin),
            Step::Restore { .. } => return Err(OperationError::Failed),
            // An archive is unpacked, a link made and a value changed only on this PC.
            Step::Unpack { .. } | Step::Link { .. } | Step::Edit { .. } => return Err(OperationError::NotSupported),
        })
    }

    fn copy(&mut self, from: &Path, to: &Path, replace: bool, moving: bool) -> Result<plugin::Step, OperationError> {
        Ok(plugin::Step::Copy { from: self.end(from)?, to: self.end(to)?, replace, moving })
    }
}

impl Worker<'_> {
    /// Like [`Self::perform`], for steps of one kind that have to do with servers.
    pub fn perform_remote(&self, steps: &[Step], finish: bool, heard: &mut dyn FnMut()) -> Vec<Outcome> {
        steps.chunks(MOST).flat_map(|steps| self.ask_remote(steps, finish, heard)).collect()
    }

    fn ask_remote(&self, steps: &[Step], finish: bool, heard: &mut dyn FnMut()) -> Vec<Outcome> {
        let mut servers = Servers::default();
        let (mut asked, mut places) = (Vec::new(), Vec::new());
        let mut outcomes = Vec::with_capacity(steps.len());
        for (at, step) in steps.iter().enumerate() {
            let failed = match servers.step(step) {
                Ok(step) => {
                    asked.push(step);
                    places.push(at);
                    // Until we hear how it ended.
                    Some(OperationError::Cancelled)
                }
                Err(reason) => {
                    self.talk.halt_on(reason);
                    Some(reason)
                }
            };
            outcomes.push(Outcome { now_at: None, failed });
        }
        let Some(remote) = servers.remote.filter(|_| !asked.is_empty()) else { return outcomes };

        let mut last = Progress::default();
        let mut heard_of = vec![false; places.len()];
        let mut take = |part| {
            match part {
                Part::Progress(now) => {
                    last = progress(now);
                    self.talk.progress(&last);
                }
                Part::Ended(at, how) => {
                    if let (Some(place), Some(is_heard)) = (places.get(at), heard_of.get_mut(at)) {
                        *is_heard = true;
                        let failed = how.err().map(|code| reason(&code));
                        if let Some(reason) = failed {
                            self.talk.halt_on(reason);
                        }
                        let now_at = steps[*place].target().filter(|_| failed.is_none()).map(Path::to_owned);
                        outcomes[*place] = Outcome { now_at, failed };
                    }
                }
                Part::Items(_) | Part::Busy => {}
            }
            heard();
        };
        // What completes something half done goes on, and the plugin itself ends when the server is lost.
        let hold = self.hold(finish);
        let question = Question::Work { servers: servers.list, steps: asked };
        let answer = ask_resting(&remote, &question, &|| hold.wish(), &mut take);
        self.talk.batch_ended(&last);
        if let Err(reason) = answer
            && reason != OperationError::Cancelled
        {
            self.talk.halt_on(reason);
            let unknown = places.iter().zip(&heard_of).filter(|(_, is_heard)| !**is_heard);
            for (place, _) in unknown {
                outcomes[*place].failed = Some(reason);
            }
        }
        outcomes
    }

    /// Makes `folder` and those above it that are missing. When that fails, the step that needs it says why.
    pub fn make_folders(&self, folder: &Path) {
        if !is_remote(folder) {
            let _ = fs::create_dir_all(folder);
            return;
        }
        let is_missing = |folder: &&Path| matches!(look::look(folder), Ok(None));
        let missing: Vec<&Path> = folder.ancestors().take_while(is_missing).collect();
        let new = |path: &&Path| Step::New { path: path.to_path_buf(), kind: ItemKind::Folder };
        let steps: Vec<Step> = missing.iter().rev().map(new).collect();
        self.perform_remote(&steps, true, &mut || {});
    }

    /// Opens files on servers: a copy of each, which can only be read.
    pub fn open(&mut self, files: Vec<ItemPath>) {
        for file in files {
            if self.talk.stopped() {
                return;
            }
            let mut last = Progress::default();
            let hold = self.hold(false);
            let copy = copy_of(&file, u64::MAX, &|| hold.wish(), &mut |now| {
                last = progress(now);
                self.talk.progress(&last);
            });
            drop(hold);
            self.talk.batch_ended(&last);
            let opened = match copy {
                Ok(copy) => shell::open(&copy).map_err(|error| error.code()),
                Err(reason) => {
                    self.talk.halt_on(reason);
                    Err(reason.code())
                }
            };
            match opened {
                Ok(()) => self.summary.done += 1,
                // The user stopped it, or said no to Windows.
                Err(code) if code == OperationError::Cancelled.code() || code == ShellError::Cancelled.code() => {}
                Err(code) => self.fail(&file, None, code),
            }
        }
    }
}

fn progress(now: plugin::Progress) -> Progress {
    Progress {
        items_done: now.items_done,
        items_total: now.items_total,
        bytes_done: now.bytes_done,
        bytes_total: now.bytes_total,
        failures: Vec::new(),
    }
}
