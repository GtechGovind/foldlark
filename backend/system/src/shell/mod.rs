//! Opens files with other apps, runs the standard verbs, and hands places to File Explorer.
//!
//! Items that other programs add to the right-click menu are not here. Their code runs in
//! `plugins/shell-host`, never inside the app.

mod apps;
mod error;
mod explorer;
pub mod instance;
mod launch;
mod terminal;

pub use apps::{App, apps_for, choose_app, open_with};
pub use error::ShellError;
pub use explorer::open_in_file_explorer;
pub use launch::{Verb, offered_verbs, open, open_as_text, run_verb};
pub use terminal::open_terminal;
