//! Every event the app may log. A story's log proof uses these names.
//!
//! A job adds its own ending: `folder.open` writes `folder.open.start`, then
//! exactly one of `.done`, `.failed` or `.cancelled`.

pub const APP_LOG_READY: &str = "app.log.ready";
/// No window is open any more, but the app stays ready.
pub const APP_BACKGROUND: &str = "app.background";
/// The app is about to end because of a mistake in it.
pub const APP_CRASH: &str = "app.crash";
/// The last run ended with a crash.
pub const APP_CRASH_FOUND: &str = "app.crash.found";
pub const APP_READY: &str = "app.ready";
pub const APP_STOP: &str = "app.stop";

// Jobs.
pub const APP: &str = "app";
pub const A11Y_CHECK: &str = "a11y.check";
pub const ACTION_RUN: &str = "action.run";
pub const DIAGNOSTICS_EXPORT: &str = "diagnostics.export";
pub const DRAG_DROP: &str = "drag.drop";
/// Photos and files from a camera or a phone.
pub const CAMERA_IMPORT: &str = "camera.import";
pub const DRIVES_LIST: &str = "drives.list";
/// Opening folders was switched to our app or back.
pub const DEFAULT_SWITCH: &str = "default.switch";
pub const EXPLORER_IMPORT: &str = "explorer.import";
pub const EXPLORER_REFRESH: &str = "explorer.refresh";
pub const EXPLORER_START: &str = "explorer.start_with_windows";
pub const FILE_OPEN: &str = "file.open";
pub const FILTER_APPLY: &str = "filter.apply";
pub const FOLDER_OPEN: &str = "folder.open";
pub const FOLDER_WATCH: &str = "folder.watch";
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
pub const SELECTION_CHANGE: &str = "selection.change";
pub const SETTINGS_SAVE: &str = "settings.save";
pub const STORE_OPEN: &str = "store.open";
pub const STORE_UPGRADE: &str = "store.upgrade";
pub const TAB_OPEN: &str = "tab.open";
pub const LANGUAGE_CHANGE: &str = "language.change";
pub const TERMINAL_OPEN: &str = "terminal.open";
pub const THEME_CHANGE: &str = "theme.change";
pub const THUMBS_LOAD: &str = "thumbs.load";
pub const UNDO_RUN: &str = "undo.run";

// Single moments.
pub const OPERATION_CONFLICT_ANSWERED: &str = "operation.conflict.answered";
pub const OPERATION_CONFLICT_ASKED: &str = "operation.conflict.asked";
