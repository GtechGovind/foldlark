//! What a screen can ask the window to do. Screens never call each other.

use std::rc::Rc;

use backend_core::{
    actions::ActionId,
    items::ItemPath,
    navigation::Place,
    operations::sync::Change,
    organise::{ListId, ListKind, LookFor},
    store::sync::Folders,
};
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
    /// Start an installed app by its id.
    StartApp(String),
    /// Open a Windows Settings page by its `ms-settings:` address.
    OpenSettingsPage(&'static str),
    /// Change files. The transfers screen asks what must be asked, then does it.
    Work(FileWork),
    /// Tags, notes and collections.
    Organise(Organising),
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

/// What the user adds to files. The files themselves stay as they are.
#[derive(Clone, Debug)]
pub enum Organising {
    /// Puts items in a tag or a collection, or takes them out.
    Mark {
        items: Vec<ItemPath>,
        list: ListId,
        on: bool,
    },
    /// Asks for a name, and puts the items in the new list.
    New {
        kind: ListKind,
        items: Vec<ItemPath>,
    },
    /// Asks for a name, and keeps these words as a list that finds them again.
    SaveSearch(LookFor),
    /// Asks for another name or look.
    Change(ListId),
    Remove(ListId),
    /// Asks for the note of one item.
    Note(ItemPath),
}

#[derive(Clone, Debug)]
pub enum FileWork {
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
    /// Of files with the same content, one that stays and those that go.
    DeleteCopies(Vec<(ItemPath, Vec<ItemPath>)>),
    /// Makes two folders the same, as the user has seen it.
    Sync {
        folders: Folders,
        changes: Vec<Change>,
    },
    /// Copies each first path to its second one, and asks before it replaces.
    CopyPairs(Vec<(ItemPath, ItemPath)>),
    /// Items of the Recycle Bin, by their file inside the bin.
    Restore(Vec<ItemPath>),
    EmptyRecycleBin,
    Undo,
    Redo,
}
