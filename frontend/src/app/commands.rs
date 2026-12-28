//! What a screen can ask the window to do. Screens never call each other.

use std::rc::Rc;

use backend_core::{actions::ActionId, items::ItemPath, navigation::Place};
use gpui::{App, Pixels, Point, Window};

/// Asks the window to run a command. Every screen gets one when it is made.
pub type Run = Rc<dyn Fn(Command, &mut Window, &mut App)>;

#[derive(Clone, Debug)]
pub enum Command {
    /// The same as pressing its shortcut.
    Action(ActionId),
    /// Show a place in the active pane.
    Go(Place),
    GoInNewTab(Place),
    /// After a click with the middle button: in a tab or a window, as the user set.
    GoAside(Place),
    /// Go to the folder that holds this item, and select it.
    Reveal(ItemPath),
    /// Open files with their default app. Folders open here.
    Open(Vec<ItemPath>),
    OpenWith(ItemPath),
    /// The large preview of this item, which need not be in the open folder.
    Preview(ItemPath),
    /// Its path as text on the clipboard.
    CopyPath(ItemPath),
    /// A terminal in this folder.
    OpenTerminal {
        folder: ItemPath,
        as_admin: bool,
    },
    /// Sign in at a server, asking what must be asked, and then show it.
    OpenServer {
        name: String,
        then: Arrive,
    },
    /// The form to add a server, or to change the one with this name.
    EditServer(Option<String>),
    /// Take a server off the list, after a question.
    RemoveServer(String),
    /// Start an installed app by its id.
    StartApp(String),
    /// Open a Windows Settings page by its `ms-settings:` address.
    OpenSettingsPage(&'static str),
    /// Change files. The transfers screen asks what must be asked, then does it.
    Work(FileWork),
    Pin(ItemPath),
    Unpin(ItemPath),
    /// The right-click menu for what is selected in the active pane.
    ShowMenu(Point<Pixels>),
    /// Opens the settings file in a text editor.
    EditSettingsFile,
    /// Ends the app, also the part that stays ready without a window.
    QuitFully,
    /// A short message at the bottom. The text is a key from `assets/languages`.
    Tell(&'static str),
}

/// What happens once a server has let us in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Arrive {
    /// Its first folder is shown here.
    Here,
    InNewTab,
    /// This folder could not be shown before. It is tried again.
    At(ItemPath),
}

#[derive(Clone, Debug)]
pub enum FileWork {
    /// Files on a server, as copies that can only be read.
    Open(Vec<ItemPath>),
    Copy {
        items: Vec<ItemPath>,
        to: ItemPath,
    },
    Move {
        items: Vec<ItemPath>,
        to: ItemPath,
    },
    Link {
        items: Vec<ItemPath>,
        to: ItemPath,
    },
    Rename {
        item: ItemPath,
        name: String,
    },
    NewFolder {
        inside: ItemPath,
    },
    NewFile {
        inside: ItemPath,
    },
    /// To the Recycle Bin, or for good when `forever`.
    Delete {
        items: Vec<ItemPath>,
        forever: bool,
    },
    /// Items of the Recycle Bin, by their file inside the bin.
    Restore(Vec<ItemPath>),
    EmptyRecycleBin,
    Undo,
    Redo,
}
