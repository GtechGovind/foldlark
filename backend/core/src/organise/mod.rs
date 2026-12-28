//! Keeps files in order. So far: rules that sort the files of a folder.

pub mod rules;

mod workspaces;

pub use workspaces::{WorkspaceError, Workspaces};
