//! Opens files with other apps, runs the standard verbs, hands places to File Explorer, and opens
//! folders in its place when the user wants that.
//!
//! Items that other programs add to the right-click menu are not here. Their code runs in
//! `plugins/shell-host`, never inside the app.

mod apps;
mod elevate;
mod error;
mod explorer;
pub mod instance;
mod launch;
mod memory;
pub mod pipe;
pub mod program;
pub mod registry;
pub mod takeover;
mod templates;
mod terminal;
mod user;

pub use apps::{App, apps_for, choose_app, open_with};
pub use elevate::start_as_admin;
pub use error::ShellError;
pub use explorer::{is_special, open_in_file_explorer, pass_on};
pub use launch::{Verb, offered_verbs, open, open_as_text, run_verb};
pub use memory::trim_memory;
pub use templates::{Template, TemplateContent, template_folder, templates};
pub use terminal::open_terminal;
