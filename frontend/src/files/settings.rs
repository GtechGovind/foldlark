//! Follows the settings that change how folders look, and saves what the user changes in the list itself.

use std::time::Duration;

use backend_core::{
    actions::ActionId,
    items::{Show, SortBy, SortOrder},
    settings::{Settings, Typing},
};
use backend_engine::files::Look;
use gpui::Context;

use super::{FolderView, sizes::ICONS};
use crate::{
    app::{Backend, change_settings},
    ui::theme::sizes,
};

/// Zooming with the wheel changes the size many times. It is saved once, this long after the last change.
const RESTED: Duration = Duration::from_millis(400);

/// The settings that need no new rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chosen {
    pub endings: bool,
    pub thumbnails: bool,
    pub one_click: bool,
    pub typing: Typing,
}

impl Chosen {
    pub fn read(settings: &Settings) -> Self {
        Self {
            endings: settings.show_endings,
            thumbnails: settings.thumbnails,
            one_click: settings.one_click,
            typing: settings.typing,
        }
    }
}

/// The look a folder opens with.
pub fn look_of(settings: &Settings) -> Look {
    Look {
        order: SortOrder {
            by: settings.sort_by,
            descending: settings.sort_descending,
            folders_first: settings.folders_first,
        },
        is_grouped: settings.group_by_date,
        show: Show { hidden: settings.show_hidden, system: settings.show_protected },
        filter: String::new(),
    }
}

pub fn icons_of(settings: &Settings) -> f32 {
    f32::from(settings.icon_size).clamp(ICONS[0], ICONS[2])
}

impl FolderView {
    /// Call it after the settings or the sizes of the theme changed.
    pub fn settings_changed(&mut self, cx: &mut Context<Self>) {
        let settings = Backend::engine(cx).settings.read(Settings::clone);
        let sizes = sizes(cx);
        // The file keeps whole pixels, and our own size comes back from it after zooming.
        let is_ours = self.saver.is_some() || self.last_icons.round() == icons_of(&settings);
        let icons = if is_ours { self.last_icons } else { icons_of(&settings) };
        let now = (sizes.row, sizes.text, settings.open_as_icons.then_some(icons));
        if now != (self.row, self.text, self.icons) {
            self.keep_first_row(|this| (this.row, this.text, this.icons) = now);
        }
        self.last_icons = icons;
        let chosen = Chosen::read(&settings);
        if chosen.thumbnails != self.chosen.thumbnails {
            self.pictures.clear(None, cx);
        }
        self.chosen = chosen;
        let look = Look { filter: self.look.filter.clone(), ..look_of(&settings) };
        if look != self.look {
            self.look = look;
            self.look_again(cx);
        }
        cx.notify();
    }

    /// The same column again turns the order around. Dates and sizes start with the newest and largest.
    pub(super) fn sort_by(&mut self, by: SortBy, cx: &mut Context<Self>) {
        let order = &mut self.look.order;
        order.descending = if order.by == by { !order.descending } else { matches!(by, SortBy::Date | SortBy::Size) };
        order.by = by;
        let SortOrder { by, descending, .. } = *order;
        change_settings(move |settings| (settings.sort_by, settings.sort_descending) = (by, descending), cx);
        self.look_again(cx);
    }

    /// Shows or hides hidden files, system files or name endings, or divides the folder by date.
    pub(super) fn toggle(&mut self, action: ActionId, cx: &mut Context<Self>) {
        let Look { show, is_grouped, .. } = &mut self.look;
        let value = match action {
            ActionId::ShowHidden => &mut show.hidden,
            ActionId::ShowSystem => &mut show.system,
            ActionId::GroupByDate => is_grouped,
            _ => &mut self.chosen.endings,
        };
        *value = !*value;
        let value = *value;
        change_settings(
            move |settings| match action {
                ActionId::ShowHidden => settings.show_hidden = value,
                ActionId::ShowSystem => settings.show_protected = value,
                ActionId::GroupByDate => settings.group_by_date = value,
                _ => settings.show_endings = value,
            },
            cx,
        );
        // With the endings only the drawn names change, not the rows.
        if action != ActionId::ShowEndings {
            self.look_again(cx);
        }
    }

    pub(super) fn show_icons(&mut self, is_icons: bool, cx: &mut Context<Self>) {
        let icons = is_icons.then_some(self.last_icons);
        self.keep_first_row(|this| this.icons = icons);
        self.pictures.rows_changed();
        change_settings(move |settings| settings.open_as_icons = is_icons, cx);
        cx.notify();
    }

    /// Makes the icons larger or smaller.
    pub(super) fn zoom(&mut self, by: f32, cx: &mut Context<Self>) {
        let Some(icons) = self.icons else { return };
        let icons = (icons * by).clamp(ICONS[0], ICONS[2]);
        self.last_icons = icons;
        self.keep_first_row(|this| this.icons = Some(icons));
        self.saver = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RESTED).await;
            // Closing the pane drops this task, so the view is still here.
            let _ = this.update(cx, |this, cx| {
                this.saver = None;
                change_settings(move |settings| settings.icon_size = icons.round() as u16, cx);
            });
        }));
        cx.notify();
    }
}
