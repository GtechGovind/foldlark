//! Running from a folder, with everything beside the program.

use std::path::Path;

use backend_engine::portable::ReadOnlyCopy;
use gpui::{App, Global};

use crate::window;

/// Set while the app runs from a folder.
struct Portable {
    /// Its folder is read-only, and nobody was told yet.
    is_told: bool,
}

impl Global for Portable {}

/// A copy to work on, when nothing can be written to `data`.
pub fn copy_when_read_only(data: &Path) -> Option<ReadOnlyCopy> {
    // Without a copy the app still runs, and says what it cannot save.
    ReadOnlyCopy::when_needed(data, &std::env::temp_dir()).ok().flatten()
}

pub fn install(is_read_only: bool, cx: &mut App) {
    cx.set_global(Portable { is_told: !is_read_only });
}

/// Whether Windows must stay as it is, and the program must be gone from memory after its last window.
pub fn is_portable(cx: &App) -> bool {
    cx.has_global::<Portable>()
}

/// Says once that nothing will be saved.
pub fn tell_read_only(cx: &mut App) {
    if is_portable(cx) && !std::mem::replace(&mut cx.global_mut::<Portable>().is_told, true) {
        window::tell("window.read_only_copy", cx);
    }
}
