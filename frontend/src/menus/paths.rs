//! Copies paths as text, written the way other programs want them.

use backend_core::{
    actions::{ActionId, Situation},
    items::{ItemPath, PathStyle},
};
use gpui::{App, ClipboardItem, Window};

use super::{
    rows::{Menu, Row},
    work::problem,
};
use crate::app::{Backend, Command, Run};

const STYLES: [(ActionId, PathStyle, &str); 6] = [
    (ActionId::CopyName, PathStyle::Name, "menus.path.name"),
    (ActionId::CopyPathQuoted, PathStyle::Quoted, "menus.path.quoted"),
    (ActionId::CopyPathRelative, PathStyle::Relative, "menus.path.relative"),
    (ActionId::CopyPathNetwork, PathStyle::Network, "menus.path.network"),
    (ActionId::CopyPathLinux, PathStyle::Linux, "menus.path.linux"),
    (ActionId::CopyPathWeb, PathStyle::Web, "menus.path.web"),
];

/// How an action writes paths. `None` when it is about something else.
pub fn path_style(id: ActionId) -> Option<PathStyle> {
    STYLES.iter().find(|(action, ..)| *action == id).map(|(_, style, _)| *style)
}

/// For the selected items.
pub fn selected_as(now: &Situation) -> Row {
    beside(|id, _, label| Row { icon: None, ..Row::action(id, "", label, now) })
}

/// For items that are not the selection of a folder, so each command names them.
pub fn these_as(items: &[ItemPath]) -> Row {
    beside(|_, style, label| Row { icon: None, ..Row::ask("", label, Command::CopyPathsAs(items.to_vec(), style)) })
}

fn beside(row: impl Fn(ActionId, PathStyle, &'static str) -> Row) -> Row {
    let rows = STYLES.iter().map(|(id, style, label)| row(*id, *style, label)).collect();
    Row::sub("link", "menus.copy_path_as", Menu::new(vec![rows]))
}

/// Puts the paths on the clipboard as text, one in each line. Relative paths start in `from`, or in the project the
/// items belong to.
pub fn copy_paths_as(
    items: Vec<ItemPath>,
    style: PathStyle,
    from: Option<ItemPath>,
    run: Run,
    window: &mut Window,
    cx: &mut App,
) {
    let job = Backend::engine(cx).shell.path_text(items, style, from);
    window
        .spawn(cx, async move |cx| {
            let text = match job {
                Ok(job) => job.next().await.unwrap_or(Err("failed")),
                Err(_) => Err("failed"),
            };
            // The window may be closed by now. Then nobody waits for the text.
            let _ = cx.update(|window, cx| match text {
                Ok(text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
                Err(code) => run(Command::Tell(problem(code)), window, cx),
            });
        })
        .detach();
}
