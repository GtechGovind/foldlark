//! What a screen can ask the window to do. Screens never call each other.

use std::{rc::Rc, sync::Arc};

use backend_core::{
    actions::{ActionId, own::OwnCommand},
    items::{ItemPath, PathStyle},
    navigation::Place,
    operations::{edits::Field, pictures::PictureChange, sync::Change},
    organise::{ListId, ListKind, LookFor},
    settings::ColumnId,
    store::sync::Folders,
};
use backend_engine::{
    archives::How,
    drive_tools::DriveTool,
    operations::{Fetched, Import, Layout},
    shell::Content,
};
use gpui::{App, Pixels, Point, Window};

/// Asks the window to run a command. Every screen gets one when it is made.
pub type Run = Rc<dyn Fn(Command, &mut Window, &mut App)>;

/// Asks the window once this event is over. The window may read the page that asks, so that must not be busy.
pub fn run_later(run: &Run, command: Command, window: &Window, cx: &mut App) {
    let run = run.clone();
    window.defer(cx, move |window, cx| run(command, window, cx));
}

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
    /// Everything about these items, with what can be changed.
    ShowProperties(Vec<ItemPath>),
    /// Let the antivirus look at these items.
    CheckForViruses(Vec<ItemPath>),
    /// Older copies of this item that Windows kept.
    ShowVersions(ItemPath),
    /// Send these to a phone or PC nearby. The user chooses which.
    Share(Vec<ItemPath>),
    /// Its path as text on the clipboard.
    CopyPath(ItemPath),
    /// The same, written in another way.
    CopyPathsAs(Vec<ItemPath>, PathStyle),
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
    /// Tags, notes and collections.
    Organise(Organising),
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
    /// Runs a command that the user added, on what is selected.
    RunOwn(OwnCommand),
    /// Show the workspace with this name.
    OpenWorkspace(String),
    Pin(ItemPath),
    Unpin(ItemPath),
    /// Shows or hides a column of the active folder.
    ShowColumn(ColumnId, bool),
    /// The list of everything Windows can show in a column.
    ChooseColumns,
    /// The right-click menu for what is selected in the active pane.
    ShowMenu(Point<Pixels>),
    /// Takes the page of `tools` away that lies over the open folder.
    CloseCover,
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
        items: Arc<[ItemPath]>,
        list: ListId,
        on: bool,
    },
    /// Asks for a name, and puts the items in the new list.
    New {
        kind: ListKind,
        items: Arc<[ItemPath]>,
    },
    /// Asks for a name, and keeps these words as a list that finds them again.
    SaveSearch(LookFor),
    /// Asks for another name or look.
    Change(ListId),
    Remove(ListId),
    /// Asks for the note of one item.
    Note(ItemPath),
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
    /// From a camera or a phone.
    Import(Import),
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
    /// A shortcut to each item.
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
    /// The names for a folder that was just made, each inside the one before.
    Nest {
        folder: ItemPath,
        names: Vec<String>,
    },
    NewFolder {
        inside: ItemPath,
    },
    NewFile {
        inside: ItemPath,
    },
    /// A file with what another app put on the clipboard.
    Paste {
        inside: ItemPath,
        content: Content,
    },
    /// Puts items of one folder into a new folder there.
    Gather(Vec<ItemPath>),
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
    /// Of files with the same content, one that stays and those that go.
    DeleteCopies(Vec<(ItemPath, Vec<ItemPath>)>),
    /// Makes two folders the same, as the user has seen it.
    Sync {
        folders: Folders,
        changes: Vec<Change>,
    },
    /// Copies each first path to its second one, and asks before it replaces.
    CopyPairs(Vec<(ItemPath, ItemPath)>),
    /// To the Recycle Bin when the user has it on. Always asks first.
    DeleteAsking(Vec<ItemPath>),
    /// Gives all items the same new values, on everything in folders too when `inside`.
    Edit {
        items: Vec<ItemPath>,
        changes: Vec<(Field, Option<String>)>,
        inside: bool,
    },
    /// Copies an older version to a new full path.
    RestoreVersion {
        version: ItemPath,
        to: ItemPath,
    },
    /// Items of the Recycle Bin, by their file inside the bin.
    Restore(Vec<ItemPath>),
    /// Of one drive, or of all.
    EmptyRecycleBin(Option<ItemPath>),
    /// Unpacks each archive into the folder `to`.
    Extract {
        archives: Vec<ItemPath>,
        to: ItemPath,
        layout: Layout,
    },
    /// Makes the archive `to`.
    Pack {
        items: Vec<ItemPath>,
        to: ItemPath,
        how: How,
    },
    /// Collects items for a disc. The window opens Windows' disc burner once they are there.
    Burn(Vec<ItemPath>),
    /// Looks whether archives are complete.
    Test(Vec<ItemPath>),
    /// Takes items out of an open archive for a while. The window goes on once they are there.
    Fetch {
        items: Vec<ItemPath>,
        reason: Fetched,
    },
    Undo,
    Redo,
}
