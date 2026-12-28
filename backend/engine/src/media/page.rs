//! Pages that preview programs of other apps draw. They run in `plugins/shell-host`.

use std::{path::PathBuf, time::Duration};

use backend_core::logs::{Job, events::VIEWER_OPEN};
use plugin_api::{
    Plugin, PluginError,
    shell::{Ask, Image},
};

use super::Picture;
use crate::{Cancel, Events};

/// The plugin gives up by itself after 40 seconds. Office can need long to start for the first time.
const SILENCE: Duration = Duration::from_secs(45);
/// More pixels do not fit into one message of a plugin.
const MOST_PIXELS: f64 = 1_900_000.;

pub fn open(
    plugin: &Plugin,
    file: PathBuf,
    size: (u32, u32),
    events: &Events<Result<Picture, &'static str>>,
    cancel: &Cancel,
) {
    let job = Job::start(VIEWER_OPEN);
    let (width, height) = fitting(size);
    let mut has_page = false;
    let mut on_part = |image: Image| {
        if (image.width, image.height) == (width, height) && image.is_whole(width.max(height)) {
            has_page = true;
            events.send(Ok(image.into()));
        }
    };
    let ask = Ask::Page { file, width, height };
    let answer: Result<(), _> = plugin.call(&ask, SILENCE, &|| cancel.is_stopped(), &mut on_part);
    let code = match answer {
        // Dropping the job logs that it was cancelled.
        Err(PluginError::Stopped) => return,
        // What was drawn before an error can still be read.
        _ if has_page => return job.done(None),
        Err(PluginError::Failed(code)) if code == "not_found" => "not_found",
        Err(PluginError::Broken | PluginError::TooSlow) => "failed",
        // Also without the plugin: then no program can show it.
        _ => "no_preview",
    };
    job.failed(code);
    events.send(Err(code));
}

/// The same shape with as many pixels as one message can carry.
fn fitting((width, height): (u32, u32)) -> (u32, u32) {
    let (width, height) = (width.max(1), height.max(1));
    let scale = (MOST_PIXELS / (f64::from(width) * f64::from(height))).sqrt().min(1.);
    let side = |side: u32| ((f64::from(side) * scale) as u32).max(1);
    (side(width), side(height))
}

#[cfg(test)]
#[path = "../../tests/unit/media/page.rs"]
mod tests;
