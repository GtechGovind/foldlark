//! Named sets of tabs and panes, as they are written to disk.

use serde::{Deserialize, Serialize};

use crate::navigation::{SavedTab, SavedWindow, those_we_know};

/// More than this is a damaged file, not somebody's work.
const MOST: usize = 200;

/// All workspaces, in the order in which they were made.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Workspaces {
    #[serde(deserialize_with = "those_we_know")]
    workspaces: Vec<Workspace>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Workspace {
    name: String,
    #[serde(deserialize_with = "those_we_know")]
    tabs: Vec<SavedTab>,
    #[serde(default)]
    active: usize,
}

/// Why a workspace cannot be changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkspaceError {
    /// Another one has this name, maybe with other capital letters.
    NameTaken,
    NotThere,
    /// Nothing is open that could be kept, or there is no name.
    Empty,
    TooMany,
}

impl WorkspaceError {
    /// A short fixed reason for logs and for the message.
    pub fn code(self) -> &'static str {
        match self {
            Self::NameTaken => "name_taken",
            Self::NotThere => "not_there",
            Self::Empty => "empty",
            Self::TooMany => "too_many",
        }
    }
}

impl Workspaces {
    /// Reads the file. `None` when it is not one of ours.
    pub fn read(text: &[u8]) -> Option<Self> {
        let mut all: Self = serde_json::from_slice(text).ok()?;
        for workspace in &mut all.workspaces {
            workspace.tabs.retain(SavedTab::has_places);
        }
        all.workspaces.retain(|workspace| !workspace.tabs.is_empty() && !workspace.name.trim().is_empty());
        all.workspaces.truncate(MOST);
        Some(all)
    }

    /// The text of the file. `None` never happens with what we make ourselves.
    pub fn write(&self) -> Option<Vec<u8>> {
        serde_json::to_vec(self).ok()
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.workspaces.iter().map(|workspace| workspace.name.as_str())
    }

    /// The tabs of a workspace, for a window anywhere on the screen.
    pub fn get(&self, name: &str) -> Option<SavedWindow> {
        let Workspace { name, tabs, active } = self.workspaces.get(self.at(name)?)?.clone();
        Some(SavedWindow { place: None, tabs, active, workspace: Some(name) })
    }

    /// Makes a new one of the tabs of `window`, with the name that it gives.
    pub fn add(&mut self, window: SavedWindow) -> Result<(), WorkspaceError> {
        let SavedWindow { tabs, active, workspace, .. } = window;
        let name = workspace.map(|name| name.trim().to_owned()).filter(|name| !name.is_empty());
        let Some(name) = name.filter(|_| tabs.iter().any(SavedTab::has_places)) else {
            return Err(WorkspaceError::Empty);
        };
        if self.at(&name).is_some() {
            return Err(WorkspaceError::NameTaken);
        }
        if self.workspaces.len() >= MOST {
            return Err(WorkspaceError::TooMany);
        }
        self.workspaces.push(Workspace { name, tabs, active });
        Ok(())
    }

    /// Takes in how a window left its workspace. One that was removed meanwhile does not come back.
    pub fn keep(&mut self, window: SavedWindow) {
        let at = window.workspace.as_deref().and_then(|name| self.at(name));
        if let Some(workspace) = at.and_then(|at| self.workspaces.get_mut(at))
            && window.tabs.iter().any(SavedTab::has_places)
        {
            (workspace.tabs, workspace.active) = (window.tabs, window.active);
        }
    }

    pub fn rename(&mut self, old: &str, new: &str) -> Result<(), WorkspaceError> {
        let new = new.trim();
        if new.is_empty() {
            return Err(WorkspaceError::Empty);
        }
        let at = self.at(old).ok_or(WorkspaceError::NotThere)?;
        // Only other capital letters are fine.
        if self.at(new).is_some_and(|other| other != at) {
            return Err(WorkspaceError::NameTaken);
        }
        self.workspaces[at].name = new.into();
        Ok(())
    }

    /// Forgets the name and its tabs. Files and folders are not touched.
    pub fn remove(&mut self, name: &str) -> Result<(), WorkspaceError> {
        let at = self.at(name).ok_or(WorkspaceError::NotThere)?;
        self.workspaces.remove(at);
        Ok(())
    }

    fn at(&self, name: &str) -> Option<usize> {
        let name = name.trim().to_lowercase();
        self.names().position(|other| other.to_lowercase() == name)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/organise/workspaces.rs"]
mod tests;
