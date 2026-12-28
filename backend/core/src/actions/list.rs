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

/// Goes back or up, as the user set.
pub(super) const BACKSPACE: Shortcut<'static> = Shortcut { ctrl: false, alt: false, shift: false, key: "backspace" };

/// Second shortcuts, for people who come from other programs.
pub(super) const ALSO: &[(Option<Shortcut<'static>>, ActionId)] = &[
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
    NewPrivateWindow  "action.new_private_window"  Window None, [];
    NewTab            "action.new_tab"             Window ctrl("t"), [];
    CloseTab          "action.close_tab"           Window ctrl("w"), [];
    ReopenTab         "action.reopen_tab"          Window ctrl_shift("t"), [ClosedTab];
    BringBackSession  "action.bring_back_session"  Window None, [LastSession];
    NextTab           "action.next_tab"            Window ctrl("tab"), [];
    PreviousTab       "action.previous_tab"        Window ctrl_shift("tab"), [];
    MoveTabLeft       "action.move_tab_left"       Window ctrl_shift("pageup"), [];
    MoveTabRight      "action.move_tab_right"      Window ctrl_shift("pagedown"), [];
    DuplicateTab      "action.duplicate_tab"       Window None, [];
    PinTab            "action.pin_tab"             Window None, [];
    MoveTabToWindow   "action.move_tab_to_window"  Window None, [];
    ShowTerminal      "action.show_terminal"       Window ctrl("j"), [];
    SaveWorkspace     "action.save_workspace"      Window None, [Kept];
    RenameWorkspace   "action.rename_workspace"    Window None, [Workspace];
    RemoveWorkspace   "action.remove_workspace"    Window None, [Workspace];

    // Panes.
    SplitPanes        "action.split_panes"         Window ctrl_shift("p"), [];
    SplitDown         "action.split_down"          Window ctrl_shift("d"), [];
    SwitchPane        "action.switch_pane"         Window key("f6"), [OtherPane];
    SwapPanes         "action.swap_panes"          Window ctrl("u"), [OtherPane];
    CopyToOtherPane   "action.copy_to_other_pane"  Files shift("f5"), [OtherPane, OtherFolder, Selection, FilesHere];
    MoveToOtherPane   "action.move_to_other_pane"  Files shift("f6"), [OtherPane, OtherFolder, Selection, FilesHere, OnDisk];
    CopyTo            "action.copy_to"             Files None, [Selection, FilesHere];
    MoveTo            "action.move_to"             Files None, [Selection, FilesHere, OnDisk];

    // Going places.
    GoBack            "action.go_back"             Window alt("left"), [Back];
    GoForward         "action.go_forward"          Window alt("right"), [Forward];
    GoUp              "action.go_up"               Window alt("up"), [Up];
    OpenStack         "action.open_stack"          Window alt("down"), [Folder];
    GoHome            "action.go_home"             Window alt("home"), [];
    OpenRecycleBin    "action.open_recycle_bin"    Window None, [];
    OpenPhotos        "action.open_photos"         Window None, [];
    ImportPhotos      "action.import_photos"       Window None, [];
    ShowThisPc        "action.show_this_pc"        Window None, [];
    ShowNetwork       "action.show_network"        Window None, [];
    MapDrive          "action.map_drive"           Window None, [];
    ShowLibraries     "action.show_libraries"      Window None, [];
    ShowControlPanel  "action.show_control_panel"  Window None, [];
    ShowChanges       "action.show_changes"        Window None, [];
    ShowSpace         "action.show_space"          Window None, [];
    EditAddress       "action.edit_address"        Window alt("d"), [];
    FindVisited       "action.find_visited"        Window ctrl("g"), [];
    OpenPin1          "action.open_pin_1"          Window alt("1"), [Pin(1)];
    OpenPin2          "action.open_pin_2"          Window alt("2"), [Pin(2)];
    OpenPin3          "action.open_pin_3"          Window alt("3"), [Pin(3)];
    OpenPin4          "action.open_pin_4"          Window alt("4"), [Pin(4)];
    OpenPin5          "action.open_pin_5"          Window alt("5"), [Pin(5)];
    OpenPin6          "action.open_pin_6"          Window alt("6"), [Pin(6)];
    OpenPin7          "action.open_pin_7"          Window alt("7"), [Pin(7)];
    OpenPin8          "action.open_pin_8"          Window alt("8"), [Pin(8)];
    OpenPin9          "action.open_pin_9"          Window alt("9"), [Pin(9)];
    ConnectToServer   "action.connect_to_server"   Window None, [];
    Refresh           "action.refresh"             Window key("f5"), [];

    // How the folder looks.
    ViewDetails       "action.view_details"        Window ctrl("1"), [];
    ViewIcons         "action.view_icons"          Window ctrl("2"), [];
    ViewNames         "action.view_names"          Window ctrl("3"), [];
    ViewTiles         "action.view_tiles"          Window ctrl("4"), [];
    ViewColumns       "action.view_columns"        Window ctrl("5"), [];
    ViewFlat          "action.view_flat"           Window None, [Folder];
    ViewBelow         "action.view_below"          Window None, [Folder];
    ViewSameContent   "action.view_same_content"   Window None, [Folder];
    ViewEverywhere    "action.view_everywhere"     Window None, [Folder];
    ResetView         "action.reset_view"          Window None, [Folder];
    LargerIcons       "action.larger_icons"        Window None, [];
    SmallerIcons      "action.smaller_icons"       Window None, [];
    SortByName        "action.sort_by_name"        Window None, [];
    SortByDate        "action.sort_by_date"        Window None, [];
    SortByType        "action.sort_by_type"        Window None, [];
    SortBySize        "action.sort_by_size"        Window None, [];
    FilterFolder      "action.filter_folder"       Window ctrl("f"), [];
    GroupByDate       "action.group_by_date"       Window ctrl_shift("g"), [FilesHere];
    GroupByType       "action.group_by_type"       Window None, [FilesHere];
    GroupBySize       "action.group_by_size"       Window None, [FilesHere];
    GroupByName       "action.group_by_name"       Window None, [FilesHere];
    FoldersFirst      "action.folders_first"       Window None, [];
    FitColumns        "action.fit_columns"         Window None, [];
    FoldGroups        "action.fold_groups"         Window None, [FilesHere];
    ShowDetails       "action.show_details"        Window alt("p"), [];
    ShowHidden        "action.show_hidden"         Window ctrl("h"), [];
    ShowSystem        "action.show_system"         Window ctrl_shift("h"), [];
    ShowEndings       "action.show_endings"        Window ctrl_shift("e"), [];
    ShowChecksums     "action.show_checksums"      Window None, [Folder];

    // Selecting.
    SelectAll         "action.select_all"          Files ctrl("a"), [];
    InvertSelection   "action.invert_selection"    Files ctrl_shift("a"), [];
    SelectMatching    "action.select_matching"     Files ctrl_shift("l"), [];
    SelectNext        "action.select_next"         Files None, [];
    SelectPrevious    "action.select_previous"     Files None, [];
    SelectFirst       "action.select_first"        Files None, [];
    SelectLast        "action.select_last"         Files None, [];
    ClearSelection    "action.clear_selection"     Files key("escape"), [];

    // The selected items.
    Open              "action.open"                Files key("enter"), [Selection];
    OpenInNewTab      "action.open_in_new_tab"     Files ctrl("enter"), [Selection];
    OpenWith          "action.open_with"           Files None, [Selection, FilesHere, OnDisk, OnThisPc];
    OpenInEditor      "action.open_in_editor"      Files ctrl_shift("o"), [Folder, OnDisk, OnThisPc];
    OpenTerminal      "action.open_terminal"       Files shift("f4"), [Folder, OnDisk, OnThisPc];
    OpenTerminalAsAdmin "action.open_terminal_as_admin" Files None, [Folder, OnDisk, OnThisPc];
    ShowInExplorer    "action.show_in_explorer"    Files None, [FilesHere, OnDisk, OnThisPc];
    Preview           "action.preview"             Files key("space"), [Selection];
    Pin               "action.pin"                 Files None, [Selection, OnDisk];
    Cut               "action.cut"                 Files ctrl("x"), [Selection, FilesHere, OnDisk];
    Copy              "action.copy"                Files ctrl("c"), [Selection, FilesHere];
    Share             "action.share"               Window ctrl_shift("s"), [];
    GoToTarget        "action.go_to_target"        Files None, [OneItem, FilesHere];
    CopyPath          "action.copy_path"           Files ctrl_shift("c"), [Selection];
    CopyName          "action.copy_name"           Files None, [Selection];
    CopyPathQuoted    "action.copy_path_quoted"    Files None, [Selection];
    CopyPathRelative  "action.copy_path_relative"  Files None, [Selection];
    CopyPathNetwork   "action.copy_path_network"   Files None, [Selection, OnDisk, OnThisPc];
    CopyPathLinux     "action.copy_path_linux"     Files None, [Selection, OnDisk, OnThisPc];
    CopyPathWeb       "action.copy_path_web"       Files None, [Selection];
    Paste             "action.paste"               Files ctrl("v"), [Clipboard, Folder, CanChange];
    PasteSpecial      "action.paste_special"       Files ctrl_shift("v"), [Content, Folder, CanChange];
    MakeLink          "action.make_link"           Files None, [Selection, Folder, OnDisk, OnThisPc];
    Rename            "action.rename"              Files key("f2"), [Selection, FilesHere, CanChange];
    Checksums         "action.checksums"           Files None, [Selection, FilesHere, OnDisk, OnThisPc];
    ChangePictures    "action.change_pictures"     Files None, [Selection, FilesHere, OnDisk, OnThisPc];
    SplitInto10Mb     "action.split_10_mb"         Files None, [OneItem, FilesHere, OnDisk, OnThisPc];
    SplitInto100Mb    "action.split_100_mb"        Files None, [OneItem, FilesHere, OnDisk, OnThisPc];
    SplitInto1Gb      "action.split_1_gb"          Files None, [OneItem, FilesHere, OnDisk, OnThisPc];
    SplitInto4Gb      "action.split_4_gb"          Files None, [OneItem, FilesHere, OnDisk, OnThisPc];
    JoinParts         "action.join_parts"          Files None, [OneItem, FilesHere, OnDisk, OnThisPc];
    FolderRules       "action.folder_rules"        Window None, [Folder, OnDisk, OnThisPc];
    EditCommands      "action.edit_commands"       Window None, [];
    SaveListAsText    "action.save_list_as_text"   Window None, [Folder, OnDisk, OnThisPc];
    SaveListAsCsv     "action.save_list_as_csv"    Window None, [Folder, OnDisk, OnThisPc];
    SaveListAsJson    "action.save_list_as_json"   Window None, [Folder, OnDisk, OnThisPc];
    PrintList         "action.print_list"          Window None, [Folder, OnDisk, OnThisPc];
    Delete            "action.delete"              Files key("delete"), [Selection, FilesHere, CanChange];
    DeleteForever     "action.delete_forever"      Files shift("delete"), [Selection, CanChange];
    KeepOnThisPc      "action.keep_on_this_pc"     Files None, [Selection, OnDisk, OnThisPc, Cloud];
    FreeUpSpace       "action.free_up_space"       Files None, [Selection, OnDisk, OnThisPc, Cloud];
    CheckForViruses   "action.check_for_viruses"   Files None, [FilesHere, OnDisk, OnThisPc];
    OlderVersions     "action.older_versions"      Files None, [FilesHere, OnDisk, OnThisPc];
    ShowProperties    "action.show_properties"     Files alt("enter"), [FilesHere, OnDisk, OnThisPc];
    NewFolder         "action.new_folder"          Files ctrl_shift("n"), [Folder, CanChange];
    FolderFromSelection "action.folder_from_selection" Files None, [Selection, Folder, OnDisk, OnThisPc];
    NewFile           "action.new_file"            Files None, [Folder, CanChange];
    RestoreFromBin    "action.restore_from_bin"    Files None, [Selection, RecycleBin];
    EmptyRecycleBin   "action.empty_recycle_bin"   Window None, [];

    // Pages that work on many files at once.
    FindDuplicates    "action.find_duplicates"     Window None, [Folder, OnDisk, OnThisPc];
    Compare           "action.compare"             Window None, [Two, OnDisk, OnThisPc];
    SyncFolders       "action.sync_folders"        Window None, [Two, OnDisk, OnThisPc];

    // Collecting from many folders.
    PutOnShelf        "action.put_on_shelf"        Files ctrl_shift("b"), [Selection, FilesHere, OnDisk, OnThisPc];
    ShowShelf         "action.show_shelf"          Window ctrl("b"), [];

    // Archives.
    ExtractHere       "action.extract_here"        Files None, [Folder, Packed];
    ExtractToFolder   "action.extract_to_folder"   Files None, [Folder, Archives];
    ExtractSmart      "action.extract_smart"       Files None, [Folder, Archives];
    ExtractTo         "action.extract_to"          Files None, [Folder, Packed];
    MakeArchive       "action.make_archive"        Files None, [Selection, Folder, OnDisk, OnThisPc];
    TestArchive       "action.test_archive"        Files None, [Folder, Archives];

    // Undo.
    Undo              "action.undo"                Files ctrl("z"), [Undo];
    Redo              "action.redo"                Files ctrl("y"), [Redo];
    ShowUndoHistory   "action.show_undo_history"   Window None, [];
}
