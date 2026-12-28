use std::path::PathBuf;

use backend_core::{items::ItemKind, operations::names::check_name, settings::Server};
use plugin_api::remote::Entry;

use crate::{
    here, pool,
    session::{BAD_NAME, Problem, join, split},
    stop::Stop,
};

/// Something on this PC or on a server.
#[derive(Clone, Debug)]
pub enum Place<'a> {
    Here(PathBuf),
    There(&'a Server, String),
}

impl<'a> Place<'a> {
    pub fn is_top(&self) -> bool {
        match self {
            Self::Here(path) => path.parent().is_none(),
            Self::There(_, path) => path.is_empty(),
        }
    }

    /// `path` is as `Item::path`.
    pub fn inside(&self, path: &str) -> Self {
        if path.is_empty() {
            return self.clone();
        }
        match self {
            Self::Here(own) => Self::Here(own.join(path.replace('/', "\\"))),
            Self::There(server, own) => Self::There(server, join(own, path)),
        }
    }

    /// Another name in the same folder.
    pub fn beside(&self, name: &str) -> Self {
        match self {
            Self::Here(path) => Self::Here(path.with_file_name(name)),
            Self::There(server, path) => Self::There(server, join(split(path).0, name)),
        }
    }

    /// Names such as "nul" mean a device on this PC, whatever folder they are in.
    pub fn check(&self) -> Result<(), Problem> {
        match self {
            Self::Here(path) => {
                let name = path.file_name().and_then(|name| name.to_str()).ok_or(BAD_NAME)?;
                check_name(name).map_err(|_| BAD_NAME)
            }
            Self::There(..) => Ok(()),
        }
    }

    pub fn look(&self, stop: &Stop) -> Result<Option<Entry>, Problem> {
        match self {
            Self::Here(path) => here::look(path),
            Self::There(server, path) => pool::with(server, stop, |session| session.look(path)),
        }
    }

    pub fn list(&self, stop: &Stop) -> Result<Vec<Entry>, Problem> {
        match self {
            Self::Here(path) => here::list(path),
            Self::There(server, path) => pool::with(server, stop, |session| {
                let mut all = Vec::new();
                session.list(path, &mut |entries| all.extend(entries))?;
                Ok(all)
            }),
        }
    }

    pub fn new_folder(&self, stop: &Stop) -> Result<(), Problem> {
        match self {
            Self::Here(path) => here::new_folder(path),
            Self::There(server, path) => pool::with(server, stop, |session| session.new_folder(path)),
        }
    }

    pub fn remove(&self, kind: ItemKind, stop: &Stop) -> Result<(), Problem> {
        match self {
            Self::Here(path) => here::remove(path, kind),
            Self::There(server, path) => pool::with(server, stop, |session| session.remove(path, kind)),
        }
    }
}
