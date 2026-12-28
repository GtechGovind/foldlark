//! Asking an add-on one question, and counting its failures.

use std::{
    os::windows::io::{AsHandle, BorrowedHandle},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use backend_core::{
    logs::{Job, events},
    settings::{INTERFACE, Manifest, Trouble},
};
use plugin_api::{
    Lock, Plugin, PluginError,
    extensions::{Item, Question},
};
use serde::{Deserialize, de::DeserializeOwned};

use super::{Extensions, STOPPED, Stopped, given::Given, lock};
use crate::Cancel;

/// Enough to work on large files, and little enough that the PC does not notice.
const MEMORY: usize = 256 << 20;
/// Failures in a row before an add-on is switched off.
const MOST_STRIKES: u32 = 3;

pub(super) struct Program {
    version: String,
    plugin: Plugin,
    strikes: Mutex<Strikes>,
}

#[derive(Default)]
struct Strikes {
    count: u32,
    last: Option<Instant>,
}

/// An add-on sends one answer and no parts, so that it cannot go on for ever.
#[derive(Deserialize)]
enum NoPart {}

impl Extensions {
    /// Asks one question. What `check` refuses counts as rubbish.
    pub(super) fn ask<A: DeserializeOwned, T>(
        &self,
        manifest: &Manifest,
        question: &dyn Fn(Vec<Item>) -> Question,
        given: Vec<Given>,
        limit: Duration,
        cancel: &Cancel,
        check: impl FnOnce(A) -> Option<T>,
    ) -> Result<T, &'static str> {
        let job = Job::start(events::EXTENSION_RUN);
        let begun = Instant::now();
        let program = self.program(manifest);
        let files: Vec<BorrowedHandle> =
            given.iter().filter_map(|given| given.file.as_ref()).map(AsHandle::as_handle).collect();
        let question = |numbers: &[u64]| {
            let mut numbers = numbers.iter();
            let number = |given: &Given| {
                let file = given.file.as_ref().and_then(|_| numbers.next().copied());
                Item { file, ..given.item.clone() }
            };
            question(given.iter().map(number).collect())
        };
        let answer = program
            .plugin
            .call_with(&files, &question, limit, &|| cancel.is_stopped(), &mut |part: NoPart| match part {})
            .and_then(|answer| check(answer).ok_or(PluginError::Broken));
        let (error, trouble) = match answer {
            Ok(answer) => {
                *lock(&program.strikes) = Strikes::default();
                job.done(None);
                return Ok(answer);
            }
            // The log says by itself that it was cancelled.
            Err(PluginError::Stopped) => return Err("cancelled"),
            Err(PluginError::TooSlow) => ("addon_slow", Some(Trouble::Slow)),
            Err(PluginError::Broken | PluginError::GaveUp) => ("addon_broken", Some(Trouble::Crashed)),
            Err(PluginError::Failed(code)) if code == "too_much_memory" => ("addon_broken", Some(Trouble::Crashed)),
            // It says itself that it cannot do this. Its words are not ours to show.
            Err(PluginError::Failed(_)) => ("addon_failed", None),
            Err(PluginError::OtherVersion) => ("addon_too_new", None),
            Err(PluginError::Missing) => ("addon_missing", None),
        };
        job.failed(error);
        let is_last = trouble.is_some_and(|trouble| self.strike(manifest, &program, begun, trouble));
        Err(if is_last { STOPPED } else { error })
    }

    /// Counts a failure. True when it was one too many, and the add-on is off now.
    fn strike(&self, manifest: &Manifest, program: &Arc<Program>, begun: Instant, trouble: Trouble) -> bool {
        {
            let mut strikes = lock(&program.strikes);
            // The program ended under several questions at once. That is one failure.
            if strikes.last.is_some_and(|last| last > begun) {
                return false;
            }
            (strikes.count, strikes.last) = (strikes.count + 1, Some(Instant::now()));
            if strikes.count < MOST_STRIKES {
                return false;
            }
        }
        self.stop(&manifest.id);
        // When it cannot be saved, it counts until the app closes.
        let _ = self.0.settings.change(|settings| settings.stop_extension(&manifest.id, trouble));
        // Never full, and never closed while we have both ends.
        let _ = self.0.stopped.0.try_send(Stopped { name: manifest.name.clone(), trouble });
        true
    }

    fn program(&self, manifest: &Manifest) -> Arc<Program> {
        let mut running = lock(&self.0.running);
        if let Some(program) = running.get(&manifest.id).filter(|program| program.version == manifest.version) {
            return program.clone();
        }
        let path = self.folder_of(manifest).join(&manifest.program);
        let lock = Lock { name: format!("Undofold.AddOn.{}", manifest.id), memory: MEMORY, draws: false };
        let plugin = Plugin::at(path, Vec::new()).locked(lock).speaks(INTERFACE);
        let program = Arc::new(Program { version: manifest.version.clone(), plugin, strikes: Mutex::default() });
        running.insert(manifest.id.clone(), program.clone());
        program
    }

    /// Ends its program, as soon as nobody waits for an answer of it.
    pub(crate) fn stop(&self, id: &str) {
        lock(&self.0.running).remove(id);
    }
}
