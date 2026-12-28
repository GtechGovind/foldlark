//! What a screen can ask the window to do. Screens never call each other.

use std::rc::Rc;

use backend_core::{actions::ActionId, items::ItemPath, navigation::Place};
use backend_engine::drive_tools::DriveTool;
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
    /// The same for files, after the user said yes to a large download.
    OpenAndDownload(Vec<ItemPath>),
    /// Always keep these on this PC, after the same yes.
    KeepAndDownload(Vec<ItemPath>),
    /// The window of Windows in which this folder is shared with others.
    ShareFolder(ItemPath),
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
    /// A place that only File Explorer can show: a path, or a name such as `shell:AppsFolder`.
    ShowInExplorer(ItemPath),
    /// Make the drive with this top folder safe to take out.
    Eject(ItemPath),
    /// Show the inside of this disk image as a drive.
    Mount(ItemPath),
    /// Let Windows ask for the password of a drive that BitLocker has locked, or lock it again.
    UnlockDrive(ItemPath),
    LockDrive(ItemPath),
    /// Open a tool of Windows for the drive with this top folder.
    DriveTool(ItemPath, DriveTool),
    /// Take the letter of this network drive away. `force` also when programs have files open on it.
    Disconnect {
        root: ItemPath,
        force: bool,
    },
    /// Give a network folder a drive letter.
    MapDrive(Option<ItemPath>),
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
    /// To the Recycle Bin when the user has it on. Always asks first.
    DeleteAsking(Vec<ItemPath>),
    /// Items of the Recycle Bin, by their file inside the bin.
    Restore(Vec<ItemPath>),
    EmptyRecycleBin,
    Undo,
    Redo,
}
