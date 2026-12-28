//! Every event the app may log. A story's log proof uses these names.
//!
//! A job adds its own ending: `folder.open` writes `folder.open.start`, then
//! exactly one of `.done`, `.failed` or `.cancelled`.

pub const APP_LOG_READY: &str = "app.log.ready";
/// No window is open any more, but the app stays ready.
pub const APP_BACKGROUND: &str = "app.background";
pub const APP_READY: &str = "app.ready";
pub const APP_STOP: &str = "app.stop";

// Jobs.
pub const APP: &str = "app";
pub const A11Y_CHECK: &str = "a11y.check";
pub const ACTION_RUN: &str = "action.run";
/// Two folders or two files were compared.
pub const COMPARE_RUN: &str = "compare.run";
/// Files with the same content were looked for.
pub const DUPLICATES_FIND: &str = "duplicates.find";
pub const DRAG_DROP: &str = "drag.drop";
pub const DRIVES_LIST: &str = "drives.list";
/// Opening folders was switched to our app or back.
pub const DEFAULT_SWITCH: &str = "default.switch";
pub const EXPLORER_REFRESH: &str = "explorer.refresh";
pub const EXPLORER_START: &str = "explorer.start_with_windows";
pub const FILE_OPEN: &str = "file.open";
pub const FILTER_APPLY: &str = "filter.apply";
pub const FOLDER_OPEN: &str = "folder.open";
pub const FOLDER_WATCH: &str = "folder.watch";
/// The newest files on a drive that was plugged in.
pub const HOME_DEVICE: &str = "home.device";
pub const HOME_OPEN: &str = "home.open";
pub const HOME_RANK: &str = "home.rank";
pub const HOME_SAVE: &str = "home.save";
pub const HOME_WINDOWS: &str = "home.windows";
pub const INDEX_LOAD: &str = "index.load";
pub const INDEX_RESCAN: &str = "index.rescan";
pub const INDEX_SCAN: &str = "index.scan";
pub const NAV_GO: &str = "nav.go";
pub const OPERATION_RENAME: &str = "operation.rename";
pub const OPERATION_RUN: &str = "operation.run";
pub const PALETTE_OPEN: &str = "palette.open";
pub const PANE_SPLIT: &str = "pane.split";
pub const PLUGIN_CALL: &str = "plugin.call";
pub const PREVIEW_OPEN: &str = "preview.open";
pub const RECYCLE_RESTORE: &str = "recycle.restore";
pub const SEARCH_RUN: &str = "search.run";
/// Lists what a saved search finds.
pub const SEARCH_SAVED: &str = "search.saved";
pub const SELECTION_CHANGE: &str = "selection.change";
pub const STORE_OPEN: &str = "store.open";
pub const STORE_UPGRADE: &str = "store.upgrade";
pub const TAB_OPEN: &str = "tab.open";
/// A tag, a note or a collection was changed.
pub const TAG_CHANGE: &str = "tag.change";
pub const TERMINAL_OPEN: &str = "terminal.open";
pub const THEME_CHANGE: &str = "theme.change";
/// A folder was made the same as another one.
pub const SYNC_RUN: &str = "sync.run";
pub const THUMBS_LOAD: &str = "thumbs.load";
pub const UNDO_RUN: &str = "undo.run";

// Single moments.
pub const OPERATION_CONFLICT_ANSWERED: &str = "operation.conflict.answered";
pub const OPERATION_CONFLICT_ASKED: &str = "operation.conflict.asked";
