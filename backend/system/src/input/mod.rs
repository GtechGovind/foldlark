//! Files on the clipboard, and files dragged out of our window.
//!
//! Dropping files into the window is not here: the window library reports it as an event.

mod clipboard;
mod content;
mod drag;
mod formats;

pub use clipboard::{ClipboardError, clear_cut_files, files_on_clipboard, has_files_on_clipboard, put_on_clipboard};
pub use content::{Content, content_on_clipboard, has_content_on_clipboard};
pub use drag::{Dragged, drag_out};
