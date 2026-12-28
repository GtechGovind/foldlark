//! Follows the settings that change how folders look, and carries out what the user changes in the list itself.

use backend_core::{
    actions::ActionId,
    items::{Column, Common, Show, SortBy, SortOrder},
    settings::{Settings, Typing, ViewAs, ViewSource},
};
use backend_engine::files::Look;
use gpui::Context;

use super::{FolderView, sizes::ICONS};
use crate::{
    app::{Backend, change_settings},
    ui::theme::sizes,
};

/// The settings that need no new rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chosen {
    pub endings: bool,
    pub thumbnails: bool,
    pub one_click: bool,
    pub empty_goes_up: bool,
    pub typing: Typing,
    pub full_dates: bool,
    pub mark_new: bool,
    pub mark_large: bool,
    pub mark_types: bool,
}

impl Chosen {
    pub fn read(settings: &Settings) -> Self {
        Self {
            endings: settings.show_endings,
            thumbnails: settings.thumbnails,
            one_click: settings.one_click,
            empty_goes_up: settings.empty_goes_up,
            typing: settings.typing,
            full_dates: settings.full_dates,
            mark_new: settings.mark_new,
            mark_large: settings.mark_large,
            mark_types: settings.mark_types,
        }
    }
}

/// The look a folder opens with.
pub fn look_of(settings: &Settings) -> Look {
    Look {
        order: SortOrder {
            by: settings.sort_by,
            descending: settings.sort_descending,
            then: None,
            folders_first: settings.folders_first,
        },
        group: settings.group_by,
        folded: Vec::new(),
        show: Show { hidden: settings.show_hidden, system: settings.show_protected },
        filter: String::new(),
        open: Vec::new(),
        is_flat: false,
    }
}

pub fn icons_of(settings: &Settings) -> f32 {
    clamp_icons(settings.icon_size)
}

pub fn clamp_icons(size: u16) -> f32 {
    f32::from(size).clamp(ICONS[0], ICONS[2])
}

impl FolderView {
    /// Call it after the settings or the sizes of the theme changed.
    pub fn settings_changed(&mut self, cx: &mut Context<Self>) {
        let settings = Backend::engine(cx).settings.read(Settings::clone);
        let sizes = sizes(cx);
        // What the user or a rule says about this folder is stronger, and photos have a look of their own.
        let is_usual = !self.is_gallery()
            && (!settings.remember_views || matches!(self.origin.source, None | Some(ViewSource::Usual)));
        // The file keeps whole pixels, and our own size comes back from it after zooming.
        let is_ours = !is_usual || self.saver.is_some() || self.icon_size.round() == icons_of(&settings);
        let icons = if is_ours { self.icon_size } else { icons_of(&settings) };
        let view_as = if !is_usual || settings.open_as == self.seen.open_as { self.view_as } else { settings.open_as };
        let now = (sizes.row, sizes.text, view_as, icons);
        if now != (self.row, self.text, self.view_as, self.icon_size) {
            self.keep_first_row(|this| {
                (this.row, this.text, this.view_as, this.icon_size) = now;
                this.measure_names(cx);
            });
        }
        if is_usual && self.saver.is_none() && settings.columns != self.seen.columns {
            self.columns.clone_from(&settings.columns);
        }
        let chosen = Chosen::read(&settings);
        if chosen.thumbnails != self.chosen.thumbnails {
            self.pictures.clear(None, cx);
        }
        self.chosen = chosen;
        let (old, mut look) = (look_of(&self.seen), look_of(&settings));
        look.filter.clone_from(&self.look.filter);
        look.is_flat = self.look.is_flat;
        if self.view_as == ViewAs::Rows {
            look.open.clone_from(&self.look.open);
        }
        if !is_usual {
            look.order = self.look.order;
        } else if (look.order.by, look.order.descending) == (old.order.by, old.order.descending) {
            look.order = SortOrder { folders_first: look.order.folders_first, ..self.look.order };
        }
        if !is_usual || look.group == old.group {
            look.group = self.look.group;
            look.folded.clone_from(&self.look.folded);
        }
        let is_ruled_anew =
            (settings.remember_views, &settings.view_rules) != (self.seen.remember_views, &self.seen.view_rules);
        let has_other_photos = self.is_gallery() && settings.photo_folders != self.seen.photo_folders;
        self.seen = settings;
        self.added.rows_changed();
        self.go_on_with_git(cx);
        let is_other_look = (look.order, look.show) != (self.look.order, self.look.show);
        if look != self.look {
            self.look = look;
            self.look_again(cx);
        }
        if is_other_look {
            self.parents_again(cx)
        } else {
            self.parents_follow(cx)
        }
        if is_ruled_anew {
            self.find_view_again();
        }
        if has_other_photos {
            let (this, window) = (cx.weak_entity(), self.window);
            cx.defer(move |cx| {
                // The window or the pane may be closing.
                let _ = window.update(cx, |_, window, cx| this.update(cx, |this, cx| this.load(window, cx)));
            });
        }
        cx.notify();
    }

    /// The same column again turns the order around. Dates and sizes start with the newest and largest.
    pub(super) fn sort_by(&mut self, by: SortBy, cx: &mut Context<Self>) {
        let order = &mut self.look.order;
        order.descending = if order.by == by { !order.descending } else { matches!(by, SortBy::Date | SortBy::Size) };
        (order.by, order.then) = (by, None);
        let SortOrder { by, descending, .. } = *order;
        self.view_changed(move |settings| (settings.sort_by, settings.sort_descending) = (by, descending), cx);
        self.look_again(cx);
    }

    /// Decides between items that are equal in the first column. The first column itself only turns around.
    pub(super) fn sort_then_by(&mut self, by: SortBy, cx: &mut Context<Self>) {
        let order = &mut self.look.order;
        if order.by == by {
            order.descending = !order.descending;
        } else {
            let is_same = order.then.filter(|then| then.by == by);
            let descending = is_same.map_or(matches!(by, SortBy::Date | SortBy::Size), |then| !then.descending);
            order.then = Some(Column { by, descending });
        }
        let SortOrder { by, descending, .. } = *order;
        self.view_changed(move |settings| (settings.sort_by, settings.sort_descending) = (by, descending), cx);
        self.look_again(cx);
    }

    /// Divides the folder by this column. The same one again ends it.
    pub(super) fn group_by(&mut self, by: SortBy, cx: &mut Context<Self>) {
        let group = (self.look.group != Some(by)).then_some(by);
        self.look.group = group;
        self.look.folded.clear();
        self.view_changed(move |settings| settings.group_by = group, cx);
        self.look_again(cx);
    }

    /// Shows only the title of a group, or its items again.
    pub(super) fn fold(&mut self, group: &Common, cx: &mut Context<Self>) {
        let folded = &mut self.look.folded;
        match folded.iter().position(|other| other == group) {
            Some(at) => _ = folded.remove(at),
            None => folded.push(group.clone()),
        }
        self.fold_changed(cx);
    }

    /// Folds every group, or unfolds them when all are folded.
    pub(super) fn fold_all(&mut self, cx: &mut Context<Self>) {
        let groups = &self.rows.groups;
        let are_all = groups.iter().all(|group| group.is_folded);
        self.look.folded = if are_all { Vec::new() } else { groups.iter().map(|group| group.common.clone()).collect() };
        self.fold_changed(cx);
    }

    /// The order stays, so the list stays where it is too.
    fn fold_changed(&mut self, cx: &mut Context<Self>) {
        // How all folders look does not say which groups are folded.
        if self.seen.remember_views {
            self.view_changed(|_| {}, cx);
        }
        self.look_again(cx);
        self.look_changed = false;
    }

    /// With folders first, or all sorted together.
    pub(super) fn toggle_folders_first(&mut self, cx: &mut Context<Self>) {
        let is_on = !self.look.order.folders_first;
        self.look.order.folders_first = is_on;
        self.view_changed(move |settings| settings.folders_first = is_on, cx);
        self.look_again(cx);
    }

    /// Shows or hides hidden files, system files or name endings.
    pub(super) fn toggle(&mut self, action: ActionId, cx: &mut Context<Self>) {
        let show = &mut self.look.show;
        let value = match action {
            ActionId::ShowHidden => &mut show.hidden,
            ActionId::ShowSystem => &mut show.system,
            _ => &mut self.chosen.endings,
        };
        *value = !*value;
        let value = *value;
        match action {
            ActionId::ShowHidden => change_settings(move |settings| settings.show_hidden = value, cx),
            ActionId::ShowSystem => change_settings(move |settings| settings.show_protected = value, cx),
            _ => change_settings(move |settings| settings.show_endings = value, cx),
        }
        // With the endings only the drawn names change, not the rows.
        if action != ActionId::ShowEndings {
            self.look_again(cx);
            self.parents_again(cx);
        }
    }

    pub(super) fn show_as(&mut self, view_as: ViewAs, cx: &mut Context<Self>) {
        self.keep_first_row(|this| {
            this.view_as = view_as;
            this.measure_names(cx);
        });
        self.pictures.rows_changed();
        self.close_in_place(cx);
        self.parents_follow(cx);
        self.view_changed(move |settings| settings.open_as = view_as, cx);
        cx.notify();
    }

    /// Makes the icons larger or smaller.
    pub(super) fn zoom(&mut self, by: f32, cx: &mut Context<Self>) {
        let Some(icons) = self.icons() else { return };
        let icons = (icons * by).clamp(ICONS[0], ICONS[2]);
        self.keep_first_row(|this| {
            this.icon_size = icons;
            this.measure_names(cx);
        });
        self.view_changes(cx);
    }
}
