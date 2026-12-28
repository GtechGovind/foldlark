//! What is different for the photos: they open as large icons, by month with the newest first.

use backend_core::{
    items::{SortBy, SortOrder},
    navigation::Place,
};
use gpui::{Context, PathPromptOptions, Window};

use super::{FolderView, settings::look_of};
use crate::app::{Backend, change_settings};

impl FolderView {
    pub(super) fn is_gallery(&self) -> bool {
        self.place == Place::Photos
    }

    /// Photos have a look of their own, which never changes the one of folders. Call it before the rows are read.
    pub(super) fn look_for_place(&mut self) {
        let is_gallery = self.is_gallery();
        if std::mem::replace(&mut self.has_gallery_look, is_gallery) == is_gallery {
            return;
        }
        self.look = look_of(&self.seen);
        self.icons = self.seen.open_as_icons.then_some(self.last_icons);
        if is_gallery {
            self.look.order = SortOrder { by: SortBy::Date, descending: true, ..self.look.order };
            self.look.is_grouped = true;
            self.icons = Some(self.last_icons);
        }
    }

    /// Adds folders to the photos and shows them.
    pub(super) fn choose_photo_folders(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: false, directories: true, multiple: true, prompt: None };
        let chosen = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |this, cx| {
            // Nothing comes when the user closes the question.
            let Ok(Ok(Some(folders))) = chosen.await else { return };
            // The pane may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| {
                let engine = Backend::engine(cx);
                let usual = engine.photos.folders(&engine.settings);
                change_settings(move |settings| settings.add_photo_folders(&usual, &folders), cx);
                this.load(window, cx);
            });
        })
        .detach();
    }
}
