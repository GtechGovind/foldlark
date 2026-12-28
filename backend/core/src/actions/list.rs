//! The one list. Actions without a shortcut are reached from menus and Ctrl K.
//!
//! Shortcuts use letters, not signs, because signs move between keyboard layouts.

use super::{
    Action,
    Area::{Files, Window},
    Needs::{self, *},
    Shortcut,
};

const fn key(key: &'static str) -> Option<Shortcut<'static>> {
    Some(Shortcut { ctrl: false, alt: false, shift: false, key })
}

const fn ctrl(key: &'static str) -> Option<Shortcut<'static>> {
    Some(Shortcut { ctrl: true, alt: false, shift: false, key })
}

const fn alt(key: &'static str) -> Option<Shortcut<'static>> {
    Some(Shortcut { ctrl: false, alt: true, shift: false, key })
}

const fn shift(key: &'static str) -> Option<Shortcut<'static>> {
    Some(Shortcut { ctrl: false, alt: false, shift: true, key })
}

const fn ctrl_shift(key: &'static str) -> Option<Shortcut<'static>> {
    Some(Shortcut { ctrl: true, alt: false, shift: true, key })
}

/// Second shortcuts, for people who come from other programs. Off while typing text.
pub(super) const ALSO: &[(Option<Shortcut<'static>>, ActionId)] = &[
    (key("backspace"), ActionId::GoBack),
    (ctrl("l"), ActionId::EditAddress),
    (key("f4"), ActionId::EditAddress),
    (ctrl("e"), ActionId::ShowCommands),
    (key("f3"), ActionId::ShowCommands),
];

/// Makes the ids and the table from the same lines, so neither can miss one.
macro_rules! actions {
    ($($id:ident $name:literal $area:ident $shortcut:expr, $needs:expr;)*) => {
        /// Names one action.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum ActionId { $($id),* }

        /// Every action of the app.
        pub const ACTIONS: &[Action] = &[$(Action {
            id: ActionId::$id,
            name: $name,
            shortcut: $shortcut,
            area: $area,
            needs: { const NEEDS: &[Needs] = &$needs; NEEDS },
        }),*];
    };
}

actions! {
    // Window and tabs.
    ShowHelp          "action.show_help"           Window key("f1"), [];
    ShowCommands      "action.show_commands"       Window ctrl("k"), [];
    OpenSettings      "action.open_settings"       Window ctrl(","), [];
    NewWindow         "action.new_window"          Window ctrl("n"), [];
    NewTab            "action.new_tab"             Window ctrl("t"), [];
    CloseTab          "action.close_tab"           Window ctrl("w"), [];
    NextTab           "action.next_tab"            Window ctrl("tab"), [];
    PreviousTab       "action.previous_tab"        Window ctrl_shift("tab"), [];
    MoveTabLeft       "action.move_tab_left"       Window ctrl_shift("pageup"), [];
    MoveTabRight      "action.move_tab_right"      Window ctrl_shift("pagedown"), [];
    DuplicateTab      "action.duplicate_tab"       Window None, [];
    PinTab            "action.pin_tab"             Window None, [];
    MoveTabToWindow   "action.move_tab_to_window"  Window None, [];

    // Panes.
    SplitPanes        "action.split_panes"         Window ctrl_shift("p"), [];
    SwitchPane        "action.switch_pane"         Window key("f6"), [OtherPane];
    CopyToOtherPane   "action.copy_to_other_pane"  Files shift("f5"), [OtherPane, OtherFolder, Selection, Folder];
    MoveToOtherPane   "action.move_to_other_pane"  Files shift("f6"), [OtherPane, OtherFolder, Selection, Folder];

    // Going places.
    GoBack            "action.go_back"             Window alt("left"), [Back];
    GoForward         "action.go_forward"          Window alt("right"), [Forward];
    GoUp              "action.go_up"               Window alt("up"), [Up];
    GoHome            "action.go_home"             Window alt("home"), [];
    OpenRecycleBin    "action.open_recycle_bin"    Window None, [];
    EditAddress       "action.edit_address"        Window alt("d"), [];
    Refresh           "action.refresh"             Window key("f5"), [];

    // How the folder looks.
    ViewDetails       "action.view_details"        Window ctrl("1"), [];
    ViewIcons         "action.view_icons"          Window ctrl("2"), [];
    LargerIcons       "action.larger_icons"        Window None, [];
    SmallerIcons      "action.smaller_icons"       Window None, [];
    SortByName        "action.sort_by_name"        Window None, [];
    SortByDate        "action.sort_by_date"        Window None, [];
    SortByType        "action.sort_by_type"        Window None, [];
    SortBySize        "action.sort_by_size"        Window None, [];
    FilterFolder      "action.filter_folder"       Window ctrl("f"), [];
    GroupByDate       "action.group_by_date"       Window ctrl("g"), [Folder];
    ShowDetails       "action.show_details"        Window alt("p"), [];
    ShowHidden        "action.show_hidden"         Window ctrl("h"), [];
    ShowSystem        "action.show_system"         Window ctrl_shift("h"), [];
    ShowEndings       "action.show_endings"        Window ctrl_shift("e"), [];

    // Selecting.
    SelectAll         "action.select_all"          Files ctrl("a"), [];
    InvertSelection   "action.invert_selection"    Files ctrl_shift("a"), [];
    SelectMatching    "action.select_matching"     Files ctrl_shift("l"), [];
    ClearSelection    "action.clear_selection"     Files key("escape"), [];

    // The selected items.
    Open              "action.open"                Files key("enter"), [Selection];
    OpenInNewTab      "action.open_in_new_tab"     Files ctrl("enter"), [Selection];
    OpenWith          "action.open_with"           Files None, [Selection, Folder];
    OpenTerminal      "action.open_terminal"       Files shift("f4"), [Folder];
    OpenTerminalAsAdmin "action.open_terminal_as_admin" Files None, [Folder];
    ShowInExplorer    "action.show_in_explorer"    Files None, [Folder];
    Preview           "action.preview"             Files key("space"), [Selection];
    Pin               "action.pin"                 Files None, [Selection];
    Cut               "action.cut"                 Files ctrl("x"), [Selection, Folder];
    Copy              "action.copy"                Files ctrl("c"), [Selection, Folder];
    CopyPath          "action.copy_path"           Files ctrl_shift("c"), [Selection];
    CopyName          "action.copy_name"           Files None, [Selection];
    CopyPathQuoted    "action.copy_path_quoted"    Files None, [Selection];
    CopyPathRelative  "action.copy_path_relative"  Files None, [Selection];
    CopyPathNetwork   "action.copy_path_network"   Files None, [Selection];
    CopyPathLinux     "action.copy_path_linux"     Files None, [Selection];
    CopyPathWeb       "action.copy_path_web"       Files None, [Selection];
    Paste             "action.paste"               Files ctrl("v"), [Clipboard, Folder];
    Rename            "action.rename"              Files key("f2"), [Selection, Folder];
    Checksums         "action.checksums"           Files None, [Selection, Folder];
    ChangePictures    "action.change_pictures"     Files None, [Selection, Folder];
    SplitInto10Mb     "action.split_10_mb"         Files None, [Selection, Folder];
    SplitInto100Mb    "action.split_100_mb"        Files None, [Selection, Folder];
    SplitInto1Gb      "action.split_1_gb"          Files None, [Selection, Folder];
    SplitInto4Gb      "action.split_4_gb"          Files None, [Selection, Folder];
    JoinParts         "action.join_parts"          Files None, [Selection, Folder];
    FolderRules       "action.folder_rules"        Window None, [Folder];
    EditCommands      "action.edit_commands"       Window None, [];
    SaveListAsText    "action.save_list_as_text"   Window None, [Folder];
    SaveListAsCsv     "action.save_list_as_csv"    Window None, [Folder];
    SaveListAsJson    "action.save_list_as_json"   Window None, [Folder];
    PrintList         "action.print_list"          Window None, [Folder];
    Delete            "action.delete"              Files key("delete"), [Selection, Folder];
    DeleteForever     "action.delete_forever"      Files shift("delete"), [Selection];
    ShowProperties    "action.show_properties"     Files alt("enter"), [Folder];
    NewFolder         "action.new_folder"          Files ctrl_shift("n"), [Folder];
    NewFile           "action.new_file"            Files None, [Folder];
    RestoreFromBin    "action.restore_from_bin"    Files None, [Selection, RecycleBin];
    EmptyRecycleBin   "action.empty_recycle_bin"   Window None, [];

    // Collecting from many folders.
    PutOnShelf        "action.put_on_shelf"        Files ctrl_shift("b"), [Selection, Folder];
    ShowShelf         "action.show_shelf"          Window ctrl("b"), [];

    // Undo.
    Undo              "action.undo"                Files ctrl("z"), [Undo];
    Redo              "action.redo"                Files ctrl("y"), [Redo];
    ShowUndoHistory   "action.show_undo_history"   Window None, [];
}
