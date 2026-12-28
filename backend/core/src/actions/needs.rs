//! When an action may run, and the reason when it may not.

/// What an action needs. Its code tells the user why the action is greyed out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Needs {
    /// At least one selected item.
    Selection,
    OneItem,
    /// A real folder on screen, not Home or the Recycle Bin.
    Folder,
    /// Files in their own places: a folder, or a list of files from many, such as a tag or the photos.
    FilesHere,
    /// Not a folder on a server, which other programs cannot see.
    OnThisPc,
    RecycleBin,
    /// A folder that a cloud service keeps in step.
    Cloud,
    /// Files on the clipboard.
    Clipboard,
    /// Files, a picture or a text on the clipboard.
    Content,
    Back,
    Forward,
    Up,
    OtherPane,
    /// A real folder in the other pane, to copy or move to.
    OtherFolder,
    /// Two selected items, or a real folder in both panes.
    Two,
    Undo,
    Redo,
    /// At least this many pins.
    Pin(usize),
    /// A tab that was closed.
    ClosedTab,
    /// Windows of the last time that did not come back by themselves.
    LastSession,
    /// The window shows a workspace.
    Workspace,
    /// Not in an archive, because Windows and other apps cannot look in there.
    OnDisk,
    /// The open folder is not in an archive that can only be read.
    CanChange,
    /// Only archives are selected, or an open one with nothing selected.
    Archives,
    /// Archives, or something in an open one.
    Packed,
    /// Not a private window, which remembers nothing.
    Kept,
}

/// What is true in the active pane right now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Situation {
    pub selected: usize,
    pub in_folder: bool,
    /// A list of files from many folders is on screen: a tag, a collection, a saved search or the photos.
    pub in_list: bool,
    pub on_server: bool,
    pub in_recycle_bin: bool,
    pub in_cloud: bool,
    pub can_paste: bool,
    /// Also when a picture or a text was copied.
    pub can_paste_special: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub can_go_up: bool,
    pub is_split: bool,
    /// The other pane shows a real folder, not Home or the Recycle Bin.
    pub other_in_folder: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub can_reopen: bool,
    pub pins: usize,
    pub can_bring_back: bool,
    pub in_workspace: bool,
    /// The open folder is an archive, or in one.
    pub in_archive: bool,
    /// That archive cannot be changed.
    pub is_read_only: bool,
    /// Every selected item is an archive.
    pub only_archives: bool,
    /// Two folders are selected.
    pub two_folders: bool,
    /// The window is a private one.
    pub is_private: bool,
}

impl Needs {
    /// Whether this is true now.
    pub fn is_met(self, now: &Situation) -> bool {
        match self {
            Self::Selection => now.selected > 0,
            Self::OneItem => now.selected == 1,
            Self::Folder => now.in_folder,
            Self::FilesHere => now.in_folder || now.in_list,
            Self::OnThisPc => !now.on_server,
            Self::RecycleBin => now.in_recycle_bin,
            Self::Cloud => now.in_cloud,
            Self::Clipboard => now.can_paste,
            Self::Content => now.can_paste_special,
            Self::Back => now.can_go_back,
            Self::Forward => now.can_go_forward,
            Self::Up => now.can_go_up,
            Self::OtherPane => now.is_split,
            Self::OtherFolder => now.other_in_folder,
            Self::Two => now.selected == 2 || now.in_folder && now.other_in_folder,
            Self::Undo => now.can_undo,
            Self::Redo => now.can_redo,
            Self::Pin(number) => now.pins >= number,
            Self::ClosedTab => now.can_reopen,
            Self::LastSession => now.can_bring_back,
            Self::Workspace => now.in_workspace,
            Self::OnDisk => !now.in_archive,
            Self::CanChange => !now.is_read_only,
            Self::Archives if now.selected == 0 => now.in_archive,
            Self::Archives => now.only_archives,
            Self::Packed => now.in_archive || (now.selected > 0 && now.only_archives),
            Self::Kept => !now.is_private,
        }
    }

    /// A short fixed reason for logs and for the text beside a greyed-out action.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Selection => "nothing_selected",
            Self::OneItem => "not_one_selected",
            Self::Folder | Self::FilesHere => "not_in_folder",
            Self::OnThisPc => "on_a_server",
            Self::RecycleBin => "not_in_recycle_bin",
            Self::Cloud => "not_in_cloud",
            Self::Clipboard => "nothing_to_paste",
            Self::Content => "nothing_copied",
            Self::Back => "nothing_behind",
            Self::Forward => "nothing_ahead",
            Self::Up => "at_the_top",
            Self::OtherPane => "not_split",
            Self::OtherFolder => "not_a_folder",
            Self::Two => "not_two",
            Self::Undo => "nothing_to_undo",
            Self::Redo => "nothing_to_redo",
            Self::Pin(_) => "no_such_pin",
            Self::ClosedTab => "no_closed_tab",
            Self::LastSession => "nothing_to_bring_back",
            Self::Workspace => "no_workspace",
            Self::OnDisk => "in_archive",
            Self::CanChange => "read_only_archive",
            Self::Archives | Self::Packed => "no_archive",
            Self::Kept => "private_window",
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/actions/needs.rs"]
mod tests;
