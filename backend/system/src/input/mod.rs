//! Files and paths on the clipboard, files dragged out of our window, and keys that work in every app.
//!
//! Dropping files into the window is not here: the window library reports it as an event.

mod clipboard;
mod content;
mod copied_path;
mod drag;
mod formats;
mod hotkey;
mod pen;
mod touch;

pub use clipboard::{ClipboardError, clear_cut_files, files_on_clipboard, has_files_on_clipboard, put_on_clipboard};
pub use content::{Content, content_on_clipboard, has_content_on_clipboard};
pub use copied_path::path_on_clipboard;
pub use drag::{Dragged, drag_out, is_over_own_window};
pub use hotkey::{Hotkey, HotkeyError, Screen, Summoned, follow_hotkey, show_or_hide};
pub use pen::is_pen;
pub use touch::{Does, Finger, follow_fingers};
