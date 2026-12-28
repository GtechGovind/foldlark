//! The rules of the app: no Windows calls and no drawing, so tests run in seconds.

pub mod actions;
pub mod files;
pub mod home;
pub mod items;
pub mod locks;
pub mod logs;
pub mod navigation;
pub mod operations;
pub mod organise;
pub mod preview;
pub mod search;
pub mod settings;
pub mod store;

#[cfg(test)]
#[path = "../../../tests/shared/free_folder.rs"]
mod free_folder;
