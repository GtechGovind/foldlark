//! Everything that talks to Windows. Never call it from the window's thread.

pub mod apps;
pub mod dates;
pub mod drives;
pub mod folders;
pub mod input;
pub mod media;
pub mod network;
pub mod operations;
pub mod power;
pub mod security;
pub mod shell;
pub mod signal;
mod window;

#[cfg(test)]
#[path = "../../../tests/shared/free_folder.rs"]
mod free_folder;
