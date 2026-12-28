//! The order of the toolbar and of Home. The file has plain names, so that one from another version still counts.

use crate::actions::ActionId;

/// A button above the files, or the space between two groups of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Action(ActionId),
    /// Opens the menu with sorting and grouping.
    Arrange,
    /// Opens the menu for a new folder or file.
    New,
    Gap,
}

/// A part of the Home page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomePart {
    Continue,
    Devices,
    Apps,
    Together,
    Downloads,
    Recent,
    Drives,
}

/// More is only in a file that is not ours.
const MOST_TOOLS: usize = 60;

impl Tool {
    /// Its name in the settings file.
    pub fn name(self) -> &'static str {
        match self {
            Self::Action(id) => id.name(),
            Self::Arrange => "arrange",
            Self::New => "new",
            Self::Gap => "gap",
        }
    }

    fn named(name: &str) -> Option<Self> {
        match name {
            "arrange" => Some(Self::Arrange),
            "new" => Some(Self::New),
            "gap" => Some(Self::Gap),
            name => ActionId::named(name).map(Self::Action),
        }
    }
}

impl HomePart {
    pub const ALL: [Self; 7] =
        [Self::Continue, Self::Devices, Self::Apps, Self::Together, Self::Downloads, Self::Recent, Self::Drives];

    /// Its name in the settings file.
    pub fn name(self) -> &'static str {
        match self {
            Self::Continue => "continue",
            Self::Devices => "devices",
            Self::Apps => "apps",
            Self::Together => "together",
            Self::Downloads => "downloads",
            Self::Recent => "recent",
            Self::Drives => "drives",
        }
    }
}

/// The buttons in `names`. Unknown ones are left out, and none is there twice.
pub fn tools(names: &[String]) -> Vec<Tool> {
    let mut tools = Vec::new();
    for tool in names.iter().take(MOST_TOOLS).filter_map(|name| Tool::named(name)) {
        if tool == Tool::Gap || !tools.contains(&tool) {
            tools.push(tool);
        }
    }
    tools
}

/// Every part of Home once, in the order of `names`. What is missing there comes last.
pub fn home_parts(names: &[String]) -> Vec<HomePart> {
    let mut parts: Vec<_> = HomePart::ALL.into();
    parts.sort_by_key(|part| names.iter().position(|name| name == part.name()).unwrap_or(names.len()));
    parts
}

pub(super) fn toolbar() -> Vec<String> {
    use ActionId::*;
    let edit = [Cut, Copy, Paste, Rename, Delete].map(Tool::Action);
    let view = [ViewDetails, ViewIcons, SplitPanes, SplitDown, OpenTerminal].map(Tool::Action);
    let tools = edit.into_iter().chain([Tool::Gap, Tool::Arrange]).chain(view).chain([Tool::Gap, Tool::New]);
    tools.map(|tool| tool.name().into()).collect()
}

pub(super) fn home_order() -> Vec<String> {
    HomePart::ALL.map(|part| part.name().into()).into()
}

#[cfg(test)]
#[path = "../../tests/unit/settings/layout.rs"]
mod tests;
