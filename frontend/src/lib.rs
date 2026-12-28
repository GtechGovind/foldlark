//! The app you see. It draws and listens. All work is done by `backend-engine`.

pub mod app;
pub mod files;
pub mod home;
pub mod menus;
pub mod preview;
pub mod search;
pub mod settings;
pub mod sharing;
pub mod tools;
pub mod transfers;
pub mod ui;
pub mod window;

#[cfg(test)]
#[path = "../../tests/shared/free_folder.rs"]
mod free_folder;
