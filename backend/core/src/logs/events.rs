//! Every event the app may log. A story's log proof uses these names.
//!
//! A job adds its own ending: `folder.open` writes `folder.open.start`, then
//! exactly one of `.done`, `.failed` or `.cancelled`.

/// Comes after `app.start`, because lines from before the file is open have to wait.
pub const APP_LOG_READY: &str = "app.log.ready";
/// No window is open any more, but the app stays ready.
pub const APP_BACKGROUND: &str = "app.background";
/// The app is about to end because of a mistake in it.
pub const APP_CRASH: &str = "app.crash";
/// The last run ended with a crash.
pub const APP_CRASH_FOUND: &str = "app.crash.found";

// Jobs.
/// The whole life of the app: `.start`, `.ready` once everything runs, `.stop` when it ends, then `.done`.
/// Without an ending it was killed or crashed.
pub const APP: &str = "app";
/// A window that opens, until its first frame. For the first one the time counts from the start of the app.
pub const APP_WINDOW: &str = "app.window";
pub const A11Y_CHECK: &str = "a11y.check";
/// One job with admin rights.
pub const ADMIN_RUN: &str = "admin.run";
pub const ACTION_RUN: &str = "action.run";
pub const CLOUD_GUARD: &str = "cloud.guard";
pub const CLOUD_KEEP: &str = "cloud.keep";
pub const CLOUD_STATE: &str = "cloud.state";
pub const DIAGNOSTICS_EXPORT: &str = "diagnostics.export";
pub const BATCH_RUN: &str = "batch.run";
pub const BASKET_CHANGE: &str = "basket.change";
pub const CHECKSUM_RUN: &str = "checksum.run";
/// Two folders or two files were compared.
pub const COMPARE_RUN: &str = "compare.run";
/// Files with the same content were looked for.
pub const DUPLICATES_FIND: &str = "duplicates.find";
pub const ARCHIVE_CHANGE: &str = "archive.change";
pub const ARCHIVE_CREATE: &str = "archive.create";
pub const ARCHIVE_EXTRACT: &str = "archive.extract";
pub const ARCHIVE_LIST: &str = "archive.list";
pub const ARCHIVE_TEST: &str = "archive.test";
pub const AUTOMATION_RUN: &str = "automation.run";
pub const CLI_OPEN: &str = "cli.open";
pub const DRAG_DROP: &str = "drag.drop";
/// Photos and files from a camera or a phone.
pub const CAMERA_IMPORT: &str = "camera.import";
pub const DRIVES_LIST: &str = "drives.list";
pub const DRIVE_EJECT: &str = "drive.eject";
pub const DRIVE_LOCK: &str = "drive.lock";
pub const DRIVE_MOUNT: &str = "drive.mount";
pub const DRIVE_UNLOCK: &str = "drive.unlock";
/// Opening folders was switched to our app or back.
pub const DEFAULT_SWITCH: &str = "default.switch";
pub const EXPLORER_IMPORT: &str = "explorer.import";
pub const EXPLORER_REFRESH: &str = "explorer.refresh";
pub const EXPLORER_START: &str = "explorer.start_with_windows";
/// An add-on of somebody else was asked something.
pub const EXTENSION_RUN: &str = "extension.run";
pub const FILE_OPEN: &str = "file.open";
pub const FILTER_APPLY: &str = "filter.apply";
pub const FOLDER_OPEN: &str = "folder.open";
pub const FOLDER_WATCH: &str = "folder.watch";
/// The newest files on a drive that was plugged in.
pub const HOME_DEVICE: &str = "home.device";
/// The states of a folder's files are known. Those of its folders may follow.
pub const GIT_STATUS: &str = "git.status";
pub const HOME_OPEN: &str = "home.open";
pub const HOME_RANK: &str = "home.rank";
pub const HOME_SAVE: &str = "home.save";
pub const FOLDER_SHARE: &str = "folder.share";
pub const HOME_SHELF: &str = "home.shelf";
pub const HOME_WINDOWS: &str = "home.windows";
pub const INSPECT_OPEN: &str = "inspect.open";
/// What changed while the app was closed was looked up, without reading the whole drive.
pub const INDEX_CATCH_UP: &str = "index.catch_up";
pub const INDEX_LOAD: &str = "index.load";
pub const INDEX_RESCAN: &str = "index.rescan";
pub const INDEX_SCAN: &str = "index.scan";
pub const INDEX_SIZES: &str = "index.sizes";
pub const LOCK_FIND: &str = "lock.find";
/// Adding to the list of connections.
pub const LEDGER_WRITE: &str = "ledger.write";
pub const SHELL_ICONS: &str = "shell.icons";
pub const MENU_OPEN: &str = "menu.open";
pub const NAV_GO: &str = "nav.go";
pub const OPERATION_FAST_COPY: &str = "operation.fast_copy";
pub const OPERATION_CHECK: &str = "operation.check";
pub const NAV_SUGGEST: &str = "nav.suggest";
pub const OPERATION_RENAME: &str = "operation.rename";
pub const OPERATION_RUN: &str = "operation.run";
pub const OPERATION_VERIFY: &str = "operation.verify";
pub const PALETTE_OPEN: &str = "palette.open";
pub const PANE_SPLIT: &str = "pane.split";
pub const PLUGIN_CALL: &str = "plugin.call";
pub const PREVIEW_OPEN: &str = "preview.open";
pub const PROPERTIES_OPEN: &str = "properties.open";
pub const PROPERTIES_SAVE: &str = "properties.save";
pub const RECYCLE_RESTORE: &str = "recycle.restore";
pub const RULES_RUN: &str = "rules.run";
pub const SEARCH_CONTENT: &str = "search.content";
/// A folder on a server was opened, or the app signed in there.
pub const REMOTE_OPEN: &str = "remote.open";
pub const SEARCH_RUN: &str = "search.run";
/// Lists what a saved search finds.
pub const SEARCH_SAVED: &str = "search.saved";
pub const SESSION_RESTORE: &str = "session.restore";
pub const SESSION_SAVE: &str = "session.save";
pub const SECURITY_READ: &str = "security.read";
pub const SECURITY_SCAN: &str = "security.scan";
pub const SELECTION_CHANGE: &str = "selection.change";
pub const SETTINGS_SAVE: &str = "settings.save";
pub const SPACE_EMPTY: &str = "space.empty";
pub const SPACE_LEFTOVERS: &str = "space.leftovers";
pub const SPACE_MAP: &str = "space.map";
pub const SELECTION_KEEP: &str = "selection.keep";
pub const SHARE_PAGE: &str = "share.page";
pub const SHARE_RECEIVE: &str = "share.receive";
pub const SHARE_SEND: &str = "share.send";
pub const STORE_OPEN: &str = "store.open";
pub const STORE_UPGRADE: &str = "store.upgrade";
pub const TAB_OPEN: &str = "tab.open";
pub const LANGUAGE_CHANGE: &str = "language.change";
/// A tag, a note or a collection was changed.
pub const TAG_CHANGE: &str = "tag.change";
pub const TERMINAL_OPEN: &str = "terminal.open";
pub const TEXT_INDEX_BUILD: &str = "text_index.build";
pub const THEME_CHANGE: &str = "theme.change";
/// A folder was made the same as another one.
pub const SYNC_RUN: &str = "sync.run";
pub const THUMBS_LOAD: &str = "thumbs.load";
pub const TREE_EXPAND: &str = "tree.expand";
pub const TOUCH_MODE: &str = "touch.mode";
pub const UNDO_RUN: &str = "undo.run";
pub const WORKSPACE_OPEN: &str = "workspace.open";
pub const WORKSPACE_SAVE: &str = "workspace.save";
pub const UPDATE_CHECK: &str = "update.check";
pub const UPDATE_FETCH: &str = "update.fetch";
/// Done when the setup has started. It ends the app.
pub const UPDATE_INSTALL: &str = "update.install";
pub const VERSIONS_LIST: &str = "versions.list";
/// A file went to a program of its own to be shown: ours without any rights, or one of another app.
pub const VIEWER_OPEN: &str = "viewer.open";
/// Another order or other groups.
pub const VIEW_ARRANGE: &str = "view.arrange";
/// Finding the view that a folder opens with.
pub const VIEW_RULE: &str = "view.rule";
/// The columns of the folders above the open one.
pub const VIEW_COLUMNS: &str = "view.columns";
/// One walk through everything below a folder.
pub const VIEW_FLAT: &str = "view.flat";

// Single moments.
pub const OPERATION_CONFLICT_ANSWERED: &str = "operation.conflict.answered";
pub const OPERATION_CONFLICT_ASKED: &str = "operation.conflict.asked";
