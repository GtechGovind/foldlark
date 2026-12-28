//! Opens files with other apps, runs the standard verbs, hands places to File Explorer, and opens
//! folders in its place when the user wants that.
//!
//! Items that other programs add to the right-click menu are not here. Their code runs in
//! `plugins/shell-host`, never inside the app.

mod apps;
pub mod autoplay;
mod choices;
mod crash;
mod ease;
mod editor;
mod error;
mod explorer;
pub mod instance;
mod launch;
mod memory;
pub mod program;
pub mod registry;
pub mod takeover;
mod taskbar;
mod terminal;
mod user;

pub use apps::{App, apps_for, choose_app, open_with};
pub use choices::{explorer_choices, explorer_pins};
pub use crash::watch_crashes;
pub use ease::{ContrastColors, Ease, languages, watch_ease};
pub use editor::open_in_editor;
pub use error::ShellError;
pub use explorer::{is_special, open_in_file_explorer, pass_on};
pub use launch::{Verb, offered_verbs, open, open_as_text, run_verb};
pub use memory::trim_memory;
pub use taskbar::{JumpGroup, TaskbarProgress, set_jump_list, show_progress};
pub use terminal::open_terminal;
