//! Opens files with other apps, runs the standard verbs, hands places to File Explorer, and opens
//! folders in its place when the user wants that.
//!
//! Items that other programs add to the right-click menu are not here. Their code runs in
//! `plugins/shell-host`, never inside the app.

mod apps;
mod console;
mod error;
mod explorer;
pub mod instance;
mod launch;
mod memory;
mod names;
pub mod program;
pub mod registry;
pub mod takeover;
mod terminal;
mod user;

pub use apps::{App, apps_for, choose_app, open_with};
pub use console::{Console, History, Pipes};
pub use error::ShellError;
pub use explorer::{is_special, open_in_file_explorer, pass_on};
pub use launch::{Verb, offered_verbs, open, open_as_text, run_verb};
pub use memory::trim_memory;
pub use names::{Special, special_names, special_place};
pub use terminal::{open_named_terminal, open_terminal, quoted};
