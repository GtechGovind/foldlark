//! Ready key sets for people who know another file manager by heart.

use serde::{Deserialize, Serialize};

use super::ActionId::{self, *};

/// Whose keys the app starts from. The user's own keys come on top.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeySet {
    #[default]
    Undofold,
    FileExplorer,
    TotalCommander,
    Finder,
    Vim,
}

type Line = (ActionId, &'static [&'static str]);

/// Only what differs from our own keys. A sign typed with Shift is written as that sign, as Windows gives it. An action whose key is taken here and that has no line loses that key.
const FILE_EXPLORER: &[Line] = &[
    (ShowCommands, &["ctrl+e", "f3", "ctrl+k"]),
    (EditAddress, &["alt+d", "f4", "ctrl+l"]),
    (OpenInNewTab, &["ctrl+enter"]),
    (ShowDetails, &["alt+shift+p", "alt+p"]),
    (OpenTerminal, &["shift+f4"]),
];

const TOTAL_COMMANDER: &[Line] = &[
    (ShowCommands, &["ctrl+k", "alt+f7"]),
    (EditAddress, &["ctrl+l", "alt+d"]),
    (Preview, &["f3", "space"]),
    (OpenInEditor, &["f4"]),
    (CopyToOtherPane, &["f5"]),
    (MoveToOtherPane, &["f6"]),
    (NewFolder, &["f7"]),
    (Delete, &["f8", "delete"]),
    (Rename, &["shift+f6", "f2"]),
    (NewFile, &["shift+f4"]),
    (OpenTerminal, &["ctrl+shift+t"]),
    (SwitchPane, &["tab"]),
    (Refresh, &["ctrl+r"]),
    (GoUp, &["ctrl+pageup", "alt+up"]),
    (OpenInNewTab, &["ctrl+up", "ctrl+enter"]),
    (SortByName, &["ctrl+f3"]),
    (SortByType, &["ctrl+f4"]),
    (SortByDate, &["ctrl+f5"]),
    (SortBySize, &["ctrl+f6"]),
    (ViewDetails, &["ctrl+f2"]),
    (ViewIcons, &["ctrl+shift+f1"]),
    (FilterFolder, &["ctrl+s", "ctrl+f"]),
    (CopyPath, &["ctrl+shift+c"]),
    (InvertSelection, &["ctrl+shift+a"]),
];

/// With Ctrl in place of the Command key.
const FINDER: &[Line] = &[
    (Rename, &["enter", "f2"]),
    (Open, &["ctrl+o", "ctrl+down"]),
    (GoUp, &["ctrl+up", "alt+up"]),
    (GoBack, &["ctrl+[", "alt+left"]),
    (GoForward, &["ctrl+]", "alt+right"]),
    (GoHome, &["ctrl+shift+h", "alt+home"]),
    (EditAddress, &["ctrl+shift+g", "ctrl+l"]),
    (Preview, &["space", "ctrl+y"]),
    (Delete, &["ctrl+backspace", "delete"]),
    (ShowProperties, &["ctrl+i", "alt+enter"]),
    (ShowHidden, &["ctrl+>", "ctrl+h"]),
    (ShowSystem, &[]),
    (ViewIcons, &["ctrl+1"]),
    (ViewDetails, &["ctrl+2"]),
    (OpenInNewTab, &["ctrl+enter"]),
    (EmptyRecycleBin, &["ctrl+shift+backspace"]),
    (Redo, &["ctrl+shift+z"]),
    (CopyPath, &["ctrl+alt+c"]),
];

/// Two presses such as "g g" as in Vim. Letters without a line still jump to a file.
const VIM: &[Line] = &[
    (SelectNext, &["j"]),
    (SelectPrevious, &["k"]),
    (SelectFirst, &["g g"]),
    (SelectLast, &["shift+g"]),
    (GoUp, &["h", "alt+up"]),
    (Open, &["l", "enter"]),
    (Copy, &["y y", "ctrl+c"]),
    (Cut, &["d d", "ctrl+x"]),
    (Paste, &["p", "ctrl+v"]),
    (Delete, &["shift+d", "delete"]),
    (Undo, &["u", "ctrl+z"]),
    (Redo, &["ctrl+r", "ctrl+y"]),
    (FilterFolder, &["/", "ctrl+f"]),
    (Rename, &["c w", "f2"]),
    (NewFile, &["o"]),
    (NewFolder, &["shift+o", "ctrl+shift+n"]),
    (GoBack, &["ctrl+o", "alt+left"]),
    (GoForward, &["ctrl+i", "alt+right"]),
    (NextTab, &["g t", "ctrl+tab"]),
    (PreviousTab, &["g shift+t", "ctrl+shift+tab"]),
    (GoHome, &["g h", "alt+home"]),
    (ShowHidden, &["z h", "ctrl+h"]),
    (SelectAll, &["shift+v", "ctrl+a"]),
    (ShowCommands, &[":", "ctrl+k"]),
];

impl KeySet {
    pub const ALL: [Self; 5] = [Self::Undofold, Self::FileExplorer, Self::TotalCommander, Self::Finder, Self::Vim];

    fn lines(self) -> &'static [Line] {
        match self {
            Self::Undofold => &[],
            Self::FileExplorer => FILE_EXPLORER,
            Self::TotalCommander => TOTAL_COMMANDER,
            Self::Finder => FINDER,
            Self::Vim => VIM,
        }
    }

    /// The keys this set has for an action. `None` where it has nothing of its own.
    pub(super) fn keys(self, id: ActionId) -> Option<&'static [&'static str]> {
        self.lines().iter().find(|(action, _)| *action == id).map(|(_, keys)| *keys)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/actions/key_sets.rs"]
mod tests;
