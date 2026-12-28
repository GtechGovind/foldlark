//! Opens folders in place of File Explorer, gives them back, and starts the app with Windows.
//!
//! Nothing here happens by itself: the user turns it on in Settings.

use std::{
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use backend_core::logs::{Job, events};
use backend_system::shell::{
    ShellError, autoplay, pass_on,
    program::{self, installed_program},
    registry::Key,
    takeover, terminal_path, wait_for_selection,
};

pub use backend_system::shell::{explorer_words, takeover::Takeover, trim_memory};

use crate::Running;

/// Windows itself gives up earlier.
const SELECTS_WITHIN: Duration = Duration::from_secs(15);

type Done = Result<(), &'static str>;

/// Who opens folders now.
pub fn state() -> io::Result<Running<Takeover>> {
    Running::start("explorer state", |events, _| {
        let state = installed_program().and_then(|program| takeover::state(&Key::of_user(), &program));
        // What cannot be read is not in order either.
        events.send(state.unwrap_or(Takeover::Broken));
    })
}

/// Lets our app open folders and drives, and answer Win+E.
pub fn take_over() -> io::Result<Running<Done>> {
    job("take over", events::DEFAULT_SWITCH, || {
        let program = installed_program()?;
        program::install(&std::env::current_exe()?, &program)?;
        takeover::take_over(&Key::of_user(), &program)?;
        takeover::tell_windows();
        Ok(())
    })
}

/// Lets folders open again as they did before [`take_over`].
pub fn give_back() -> io::Result<Running<Done>> {
    job("give back", events::DEFAULT_SWITCH, give_back_registered)
}

/// Like [`give_back`], for a start that does only this. Waits until it is done.
pub fn give_back_now() -> Done {
    logged(events::DEFAULT_SWITCH, || {
        // The program is on its way out, so nothing of Windows may start it any more.
        autoplay::turn_off(&Key::of_user())?;
        give_back_registered()
    })
}

/// Whether Windows offers our app when a camera or a memory card is plugged in.
pub fn is_in_autoplay() -> io::Result<Running<bool>> {
    Running::start("autoplay state", |events, _| {
        let is_on = installed_program().and_then(|program| autoplay::is_on(&Key::of_user(), &program));
        events.send(is_on.unwrap_or(false));
    })
}

/// Adds our app to the choices of Windows' AutoPlay, or takes it out. `words` is what the choice says.
/// Which one is used stays with the user, in Windows' own settings.
pub fn set_autoplay(on: bool, words: String) -> io::Result<Running<Done>> {
    job("autoplay", events::DEFAULT_SWITCH, move || {
        let (root, program) = (Key::of_user(), installed_program()?);
        if on {
            program::install(&std::env::current_exe()?, &program)?;
            autoplay::turn_on(&root, &program, &words)?;
        } else {
            autoplay::turn_off(&root)?;
        }
        uninstall_unused(&root, &program)
    })
}

/// Starts the app without a window when the user signs in, or no longer.
pub fn start_with_windows(on: bool) -> io::Result<Running<Done>> {
    job("start with Windows", events::EXPLORER_START, move || {
        let (root, program) = (Key::of_user(), installed_program()?);
        if on {
            program::install(&std::env::current_exe()?, &program)?;
        }
        program::start_with_windows(&root, &program, on)?;
        uninstall_unused(&root, &program)
    })
}

/// Replaces the registered copy of the program when this one is newer. Returns at once.
///
/// A program made for developers never replaces the one in use.
pub fn refresh_program() {
    if cfg!(debug_assertions) {
        return;
    }
    // Without a thread it happens at the next start.
    let _ = job("refresh program", events::EXPLORER_REFRESH, || {
        let program = installed_program()?;
        if is_used(&Key::of_user(), &program)? {
            program::install(&std::env::current_exe()?, &program)?;
        }
        Ok(())
    });
}

/// Another program asked for `folder`, and may say in a moment which file in it it means. Sends the first one.
pub fn selection_in(folder: PathBuf) -> io::Result<Running<PathBuf>> {
    Running::start("selection from outside", move |events, cancel| {
        let items = wait_for_selection(&folder, SELECTS_WITHIN, &|| cancel.is_stopped());
        if let Some(item) = items.into_iter().next() {
            events.send(item);
        }
    })
}

/// Passes a place that only Windows can show on to File Explorer. For a start that does only this:
/// it waits two seconds, to notice when the place comes back to us.
pub fn show_special(place: &OsStr) -> Done {
    pass_on(place).map_err(|error| error.code())
}

fn give_back_registered() -> Result<(), ShellError> {
    let (root, program) = (Key::of_user(), installed_program()?);
    takeover::give_back(&root, &program)?;
    takeover::tell_windows();
    uninstall_unused(&root, &program)
}

/// Whether Windows starts the copy for anything.
fn is_used(root: &Key, program: &Path) -> Result<bool, ShellError> {
    Ok(takeover::state(root, program)? != Takeover::Off
        || program::starts_with_windows(root, program)?
        || autoplay::is_on(root, program)?)
}

fn uninstall_unused(root: &Key, program: &Path) -> Result<(), ShellError> {
    if !is_used(root, program)? {
        program::uninstall(program);
        if let Some(folder) = program.parent().filter(|_| !program.exists()) {
            terminal_path::remove(root, folder)?;
        }
    }
    Ok(())
}

/// A job of one step. It goes on when nobody waits for the answer any more.
fn job(
    name: &str,
    event: &'static str,
    work: impl FnOnce() -> Result<(), ShellError> + Send + 'static,
) -> io::Result<Running<Done>> {
    Running::start(name, move |events, _| _ = events.send(logged(event, work)))
}

fn logged(event: &'static str, work: impl FnOnce() -> Result<(), ShellError>) -> Done {
    let job = Job::start(event);
    let result = work().map_err(|error| error.code());
    match result {
        Ok(()) => job.done(None),
        Err(code) => job.failed(code),
    }
    result
}
