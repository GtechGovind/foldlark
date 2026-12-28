//! What a screen can ask the window to do. Screens never call each other.

use std::rc::Rc;

use backend_core::{
    actions::{ActionId, own::OwnCommand},
    items::{ItemPath, PathStyle},
    navigation::Place,
    operations::pictures::PictureChange,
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
    /// The same, written in another way.
    CopyPathsAs(Vec<ItemPath>, PathStyle),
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
    /// Runs a command that the user added, on what is selected.
    RunOwn(OwnCommand),
    Pin(ItemPath),
    Unpin(ItemPath),
    /// The right-click menu for what is selected in the active pane.
    ShowMenu(Point<Pixels>),
    /// Takes the page of `tools` away that lies over the open folder.
    CloseTool,
    /// Opens the settings file in a text editor.
    EditSettingsFile,
    /// Ends the app, also the part that stays ready without a window.
    QuitFully,
    /// A short message at the bottom. The text is a key from `assets/languages`.
    Tell(&'static str),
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
    /// All or none, each item with its new name.
    RenameMany(Vec<(ItemPath, String)>),
    NewFolder {
        inside: ItemPath,
    },
    NewFile {
        inside: ItemPath,
    },
    /// A new file with this content.
    Save {
        inside: ItemPath,
        name: String,
        content: Vec<u8>,
    },
    /// New pictures beside the old ones, or in their place.
    Pictures {
        items: Vec<ItemPath>,
        change: PictureChange,
        replace: bool,
    },
    /// Parts of `size` bytes beside a large file.
    Split {
        item: ItemPath,
        size: u64,
    },
    /// Files with their full new paths, as the rules of a folder want it.
    Sort(Vec<(ItemPath, ItemPath)>),
    /// The whole file again, from its first part.
    Join(ItemPath),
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
