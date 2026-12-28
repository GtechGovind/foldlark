//! Brings pins, view choices and options over from File Explorer. Changes nothing there.

use std::{io, path::PathBuf};

use backend_core::{
    logs::{Job, events::EXPLORER_IMPORT},
    settings::ExplorerChoices,
};
use backend_system::{
    apps::{Look, look},
    shell::{ShellError, explorer_choices, explorer_pins, registry::Key},
};

use crate::{Running, home::Home, settings::SettingsStore};

/// What came over, to tell the user.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Imported {
    pub pins: usize,
    /// Pins of folders that do not exist any more. They were left out.
    pub gone: usize,
    pub settings: usize,
}

/// Reads File Explorer and takes over what the user has not chosen here. Sends one answer, or a short reason.
pub fn import(home: &Home, settings: &SettingsStore) -> io::Result<Running<Result<Imported, &'static str>>> {
    let (home, settings) = (home.clone(), settings.clone());
    Running::start("explorer import", move |events, _| {
        let read = || Ok::<_, ShellError>((explorer_choices(&Key::of_user())?, explorer_pins()?));
        let job = Job::start(EXPLORER_IMPORT);
        let result = read().map_err(|error| error.code());
        let result = result.and_then(|(choices, pins)| take(&home, &settings, &choices, pins));
        match &result {
            Ok(imported) => job.done(Some((imported.pins + imported.settings) as u64)),
            Err(code) => job.failed(code),
        }
        events.send(result);
    })
}

fn take(
    home: &Home,
    settings: &SettingsStore,
    choices: &ExplorerChoices,
    pins: Vec<PathBuf>,
) -> Result<Imported, &'static str> {
    let mut imported = Imported::default();
    // A drive that is not connected now may come back, so only a missing folder counts as gone.
    let (gone, there): (Vec<_>, Vec<_>) = pins.into_iter().partition(|pin| matches!(look(pin), Look::Gone));
    imported.gone = gone.len();
    let is_new = |pin: &PathBuf| settings.read(|settings| !settings.is_pin_taken(&pin.to_string_lossy()));
    let new: Vec<_> = there.into_iter().filter(is_new).collect();
    // Remembered only once they are saved, so that nothing is lost when that fails.
    imported.pins = home.add_pins(&new).map_err(|error| error.code())?;
    let changed = settings.change(|settings| {
        imported.settings = settings.take_from_explorer(choices);
        new.iter().for_each(|pin| settings.pin_taken(&pin.to_string_lossy()));
    });
    changed.map_err(|error| error.code())?;
    Ok(imported)
}

#[cfg(test)]
#[path = "../tests/unit/explorer_import.rs"]
mod tests;
