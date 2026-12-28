//! Opens files with other apps, runs the standard verbs, hands places to File Explorer, and opens
//! folders in its place when the user wants that.
//!
//! Items that other programs add to the right-click menu are not here. Their code runs in
//! `plugins/shell-host`, never inside the app.

mod apps;
pub mod autoplay;
mod awake;
mod choices;
mod console;
mod crash;
mod data_folder;
mod ease;
mod editor;
mod elevate;
mod error;
mod explorer;
mod explorer_words;
mod handover;
pub mod instance;
mod launch;
mod memory;
mod message;
mod names;
mod notice;
mod own;
pub mod pipe;
pub mod program;
pub mod registry;
pub mod rules;
mod script;
mod selection;
mod shortcut;
mod shown_folder;
mod system;
pub mod takeover;
mod taskbar;
mod templates;
mod terminal;
pub mod terminal_path;
mod user;

pub use apps::{App, apps_for, choose_app, open_with};
pub use awake::Awake;
pub use choices::{explorer_choices, explorer_pins};
pub use console::{Console, History, Pipes};
pub use crash::watch_crashes;
pub use ease::{ContrastColors, Ease, languages, watch_ease};
pub use editor::open_in_editor;
pub use elevate::start_as_admin;
pub use error::ShellError;
pub use explorer::{is_special, open_in_file_explorer, pass_on};
pub use explorer_words::explorer_words;
pub use launch::{Verb, let_others_in_front, offered_verbs, open, open_as_text, run_verb};
pub use memory::trim_memory;
pub use names::{Special, special_names, special_place};
pub use notice::show_notice;
pub use own::start_program;
pub(crate) use registry::registry_text;
pub use script::run_script;
pub use selection::wait_for_selection;
pub(crate) use shortcut::{ShortcutPart, read_shortcut, write_shortcut};
pub use system::system_folder;
pub use taskbar::{JumpGroup, TaskbarProgress, set_jump_list, show_progress};
pub use templates::{Template, TemplateContent, template_folder, templates};
pub use terminal::{open_terminal, quoted};
