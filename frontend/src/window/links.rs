//! Where a link leads: going there, or staying and only seeing it.

use backend_core::{items::ItemPath, navigation::Place};
use backend_engine::{Engine, drives::Found};
use gpui::{Context, Window};

use super::{MainWindow, going::Step};
use crate::app::Backend;

impl MainWindow {
    /// Goes to the place behind the one selected link.
    pub(super) fn go_to_target(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut items = self.selected(cx);
        let Some(item) = items.pop().filter(|_| items.is_empty()) else { return };
        let engine = Backend::engine(cx).clone();
        let asked_from = self.current();
        // Not kept, because it ends by itself and does nothing when the user has gone on.
        cx.spawn_in(window, async move |this, cx| {
            let target = target_of(&engine, item).await;
            let found = match target {
                Some(target) => look(&engine, target).await,
                None => None,
            };
            // The window may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| {
                if this.current() != asked_from {
                    return;
                }
                match found {
                    None => this.tell("window.link.none", window, cx),
                    Some((folder, Found::Folder | Found::Packed)) => {
                        this.go_to(Step::To(Place::Folder(folder)), window, cx)
                    }
                    Some((file, Found::File)) => this.reveal(&file, window, cx),
                    Some((_, Found::Gone { .. })) => this.tell("window.link.gone", window, cx),
                }
            });
        })
        .detach();
    }
}

/// `None` when it is no link.
pub(super) async fn target_of(engine: &Engine, item: ItemPath) -> Option<ItemPath> {
    engine.shell.link_target(item).ok()?.next().await
}

async fn look(engine: &Engine, place: ItemPath) -> Option<(ItemPath, Found)> {
    engine.drives.look(vec![place]).ok()?.next().await
}

/// The folder behind a shortcut file, which opens here and not in File Explorer.
pub(super) async fn folder_behind(engine: &Engine, file: &ItemPath) -> Option<ItemPath> {
    if !file.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("lnk")) {
        return None;
    }
    let target = target_of(engine, file.clone()).await?;
    look(engine, target).await.filter(|(_, found)| *found == Found::Folder).map(|(folder, _)| folder)
}

#[cfg(test)]
#[path = "../../tests/unit/window/links.rs"]
mod tests;
