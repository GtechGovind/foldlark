//! Stands in for parts of `backend_engine` that are made at the same time. Has their names and types.
//!
//! To take the real ones: delete this file, take `Explore`, `Explored`, `IndexInfo` and `IndexState` from
//! `backend_engine::search`, `explorer` from `backend_engine`, and drop the imports of the two traits.

// The real ones make every value; these do not.
#![allow(dead_code)]

use std::{io, path::PathBuf, time::SystemTime};

use backend_core::settings::Settings;
use backend_engine::{
    Running,
    search::{Found, Search},
    settings::SettingsStore,
};

#[derive(Clone, Debug, PartialEq)]
pub struct IndexInfo {
    pub state: IndexState,
    pub names: u64,
    pub memory: u64,
    pub disk: u64,
    pub drives: Vec<IndexDrive>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexState {
    Off,
    Starting,
    Reading,
    Ready,
}

#[derive(Clone, Debug, PartialEq)]
pub struct IndexDrive {
    pub root: PathBuf,
    pub names: u64,
    pub reading: bool,
    pub skipped: bool,
    pub updated: Option<SystemTime>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Explore {
    Kinds,
    Largest,
    Newest,
}

#[derive(Clone, Debug)]
pub enum Explored {
    Kinds(Vec<KindShare>),
    Files(Vec<Found>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct KindShare {
    pub ending: String,
    pub files: u64,
    pub bytes: u64,
}

pub trait IndexControl {
    fn info(&self) -> IndexInfo;
    fn follow(&self, settings: &SettingsStore);
    fn rebuild(&self) -> io::Result<()>;
    fn forget(&self) -> io::Result<()>;
    fn explore(&self, view: Explore) -> io::Result<Running<Result<Explored, &'static str>>>;
}

impl IndexControl for Search {
    fn info(&self) -> IndexInfo {
        IndexInfo { state: IndexState::Off, names: 0, memory: 0, disk: 0, drives: Vec::new() }
    }

    fn follow(&self, _: &SettingsStore) {}

    fn rebuild(&self) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn forget(&self) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn explore(&self, _: Explore) -> io::Result<Running<Result<Explored, &'static str>>> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

/// Changes the settings in memory only, for a slider that is still being dragged.
pub trait TryOut {
    fn try_out(&self, change: impl FnOnce(&mut Settings));
}

impl TryOut for SettingsStore {
    fn try_out(&self, _: impl FnOnce(&mut Settings)) {}
}

pub mod explorer {
    use super::{Running, io};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Takeover {
        Off,
        On,
        Broken,
    }

    pub fn state() -> io::Result<Running<Takeover>> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn take_over() -> io::Result<Running<Result<(), &'static str>>> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn give_back() -> io::Result<Running<Result<(), &'static str>>> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn start_with_windows(_: bool) -> io::Result<Running<Result<(), &'static str>>> {
        Err(io::ErrorKind::Unsupported.into())
    }
}
