//! What other programs add to right-click menus. Their code runs in `plugins/shell-host`, never in the app.
//!
//! Without that program there is nothing to add, and the menus work all the same.

use std::{io, path::PathBuf, sync::Arc, time::Duration};

use backend_core::settings::Trouble;
use backend_system::shell::{Verb, let_others_in_front, rules::allow_menus};
use plugin_api::{
    Plugin, PluginError,
    shell::{Ask, MenuPart},
};

pub use plugin_api::shell::{AddOn, Choice, Entry, Image, Place, Target};

use crate::{Cancel, Events, Running, Shared, settings::SettingsStore};

/// The plugin leaves out what takes 2 seconds, so more silence means that it hangs itself.
const SILENCE: Duration = Duration::from_secs(5);
/// The user may leave the window of another program open as long as they want.
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// Crashes in one menu before it is left as it is.
const MOST_CRASHES: usize = 3;
/// What the plugin sends is not trusted: more or larger than this is cut off.
const MOST_ENTRIES: usize = 500;
const MOST_LEVELS: usize = 4;
const MOST_PLACES: usize = 50;
const LONGEST_LABEL: usize = 200;
const LARGEST_ICON: u32 = 64;

/// Everything about menus that needs other programs.
#[derive(Clone)]
pub struct Menus {
    plugin: Arc<Plugin>,
    settings: SettingsStore,
}

impl Menus {
    pub(crate) fn new(shared: &Shared, settings: &SettingsStore) -> Self {
        Self::with(Plugin::new("shell-host", &shared.data).frees_programs(), settings)
    }

    fn with(plugin: Plugin, settings: &SettingsStore) -> Self {
        Self { plugin: Arc::new(plugin), settings: settings.clone() }
    }

    /// Whether the right mouse button may open menus here. An administrator can turn that off.
    pub fn are_allowed(&self) -> bool {
        allow_menus()
    }

    /// The entries of other programs for `target`, one add-on after the other. Drop the job when the menu closes.
    ///
    /// An add-on that is slow or crashes is left out and named in the settings.
    pub fn entries(&self, target: Target) -> io::Result<Running<(AddOn, Vec<Entry>)>> {
        let menus = self.clone();
        Running::start("menu", move |events, cancel| {
            if menus.settings.read(|settings| settings.other_menus) {
                menus.ask(&target, events, cancel);
            }
        })
    }

    fn ask(&self, target: &Target, events: &Events<(AddOn, Vec<Entry>)>, cancel: &Cancel) {
        let mut skip: Vec<String> = self.settings.read(|settings| {
            settings.add_ons.iter().filter(|add_on| add_on.is_off).map(|add_on| add_on.id.clone()).collect()
        });
        let mut left = MOST_ENTRIES;
        for crashes in 0..MOST_CRASHES {
            let mut begun = None;
            // After a crash one by one, so that it is clear whose fault it is.
            let ask = Ask::Menu { target: target.clone(), skip: skip.clone(), one_by_one: crashes > 0 };
            let mut on_part = |part| match part {
                MenuPart::Begins(add_on) => begun = Some(add_on),
                MenuPart::Slow(add_on) => {
                    self.note(&add_on, Trouble::Slow);
                    skip.push(add_on.id);
                }
                MenuPart::Entries(add_on, entries) => {
                    skip.push(add_on.id.clone());
                    let entries = checked(entries, MOST_LEVELS, &mut left);
                    if !entries.is_empty() {
                        events.send((add_on, entries));
                    }
                }
            };
            let answer: Result<(), _> = self.plugin.call(&ask, SILENCE, &|| cancel.is_stopped(), &mut on_part);
            if answer != Err(PluginError::Broken) {
                return;
            }
            if let Some(add_on) = begun {
                self.note(&add_on, Trouble::Crashed);
                skip.push(add_on.id);
            }
        }
    }

    fn note(&self, add_on: &AddOn, trouble: Trouble) {
        let is_known = |known: &backend_core::settings::AddOn| known.id == add_on.id && known.trouble == Some(trouble);
        if !self.settings.read(|settings| settings.add_ons.iter().any(is_known)) {
            // When it cannot be saved, it counts until the app closes.
            let _ = self.settings.change(|settings| settings.note_trouble(&add_on.id, &add_on.name, trouble));
        }
    }

    /// Does what an entry stands for. Sends an error code when it failed. Dropping the job does not stop it.
    pub fn choose(&self, target: Target, choice: Choice) -> io::Result<Running<&'static str>> {
        self.run(Ask::Run { target, choice })
    }

    /// Runs a verb from [`Shell::offers`](crate::shell::Shell::offers), such as Print, or shows the properties.
    /// Sends an error code when it failed. Windows loads parts of other programs for it.
    pub fn run_verb(&self, file: PathBuf, verb: Verb) -> io::Result<Running<&'static str>> {
        self.run(Ask::Verb { file, verb: verb.name().into() })
    }

    /// The places of "Send to", sent once. Nothing is sent when they cannot be read.
    pub fn send_places(&self) -> io::Result<Running<Vec<Place>>> {
        let plugin = self.plugin.clone();
        Running::start("send-places", move |events, _| {
            let answer: Result<(), _> = plugin.call(&Ask::SendPlaces, SILENCE, &|| false, &mut |places: Vec<Place>| {
                let cleaned = places.into_iter().take(MOST_PLACES).map(|place| Place {
                    name: short(&place.name),
                    icon: place.icon.filter(|icon| icon.is_whole(LARGEST_ICON)),
                    ..place
                });
                events.send(cleaned.collect());
            });
            // The menu then says that there are none. The plugin's call is in the log.
            drop(answer);
        })
    }

    /// Sends files to one of [`Self::send_places`], or opens them with the program `to`. Sends an error code when it
    /// failed.
    pub fn send_to(&self, files: Vec<PathBuf>, to: PathBuf) -> io::Result<Running<&'static str>> {
        self.run(Ask::Send { files, to })
    }

    fn run(&self, ask: Ask) -> io::Result<Running<&'static str>> {
        let menus = self.clone();
        // Now, because it only works right after the click.
        let_others_in_front();
        Running::start("other program", move |events, _| {
            if let Some(code) = menus.wait(&ask) {
                events.send(code);
            }
        })
    }

    /// Like [`Self::run_verb`], and waits until it is done. Never call it from the window.
    pub(crate) fn run_now(&self, file: PathBuf, verb: Verb) -> Option<&'static str> {
        self.wait(&Ask::Verb { file, verb: verb.name().into() })
    }

    /// The error code, when there is something to tell.
    fn wait(&self, ask: &Ask) -> Option<&'static str> {
        let answer: Result<(), _> = self.plugin.call(ask, DAY, &|| false, &mut |(): ()| ());
        answer.err().and_then(|error| told(&error))
    }
}

/// The code to tell the user. `None` when they said no themselves.
fn told(error: &PluginError) -> Option<&'static str> {
    const KNOWN: [&str; 6] = ["access_denied", "changed", "no_add_on", "no_app", "not_found", "not_taken"];
    match error {
        PluginError::Failed(code) if code == "cancelled" => None,
        PluginError::Failed(code) => Some(KNOWN.into_iter().find(|known| known == code).unwrap_or("failed")),
        error => Some(error.code()),
    }
}

/// Cuts off what no real menu has. `left` counts over all add-ons.
fn checked(entries: Vec<Entry>, levels: usize, left: &mut usize) -> Vec<Entry> {
    let mut clean = Vec::new();
    for entry in entries {
        let label = short(&entry.label);
        if *left == 0 || label.is_empty() {
            continue;
        }
        *left -= 1;
        let had_more = !entry.below.is_empty();
        let below = if levels > 1 { checked(entry.below, levels - 1, left) } else { Vec::new() };
        if had_more && below.is_empty() {
            continue;
        }
        let icon = entry.icon.filter(|icon| icon.is_whole(LARGEST_ICON));
        clean.push(Entry { label, icon, below, ..entry });
    }
    clean
}

fn short(text: &str) -> String {
    text.chars().filter(|letter| !letter.is_control()).take(LONGEST_LABEL).collect()
}

#[cfg(test)]
#[path = "../tests/unit/menus.rs"]
mod tests;
