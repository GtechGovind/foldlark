//! The view of the open folder: taking it over when the folder opens, and remembering what the user changes.

use std::time::Duration;

use backend_core::{
    actions::ActionId,
    items::Kind,
    navigation::Place,
    settings::{Applies, Settings, View, ViewAs, ViewRule, ViewSource},
};
use backend_engine::views::Found;
use gpui::{App, Context};

use super::{FolderView, draw::header::Columns, settings::clamp_icons};
use crate::{
    app::{Backend, change_settings},
    window,
};

/// Zooming with the wheel and dragging a column change the view many times. It is saved once, this long after
/// the last change.
const RESTED: Duration = Duration::from_millis(400);

/// What is known about the view of the folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Origin {
    /// `None` until the engine has found the view.
    pub source: Option<ViewSource>,
    /// What most files in the folder are.
    pub content: Option<Kind>,
    /// The engine was asked for another look before it had found the view.
    pub has_asked: bool,
}

impl FolderView {
    /// Shows the folder as the engine says, unless the user was faster.
    pub(super) fn take_view(&mut self, found: Found, cx: &mut Context<Self>) {
        self.origin.content = found.content;
        if self.origin.source.is_some() {
            return;
        }
        self.origin.source = Some(found.source);
        let view = found.view;
        let order = view.order();
        self.look_changed |=
            !self.rows.visible.is_empty() && (self.look.order, self.look.group) != (order, view.group_by);
        self.look.order = order;
        (self.look.group, self.look.folded) = (view.group_by, view.folded);
        let stays = std::mem::take(&mut self.parents.stays);
        let view_as = if stays { ViewAs::Columns } else { view.view_as };
        self.keep_first_row(|this| {
            (this.view_as, this.icon_size) = (view_as, clamp_icons(view.icon_size));
            this.columns = view.columns.map_or_else(Columns::default, Columns::from_saved);
            this.measure_names(cx);
        });
        self.pictures.rows_changed();
        self.parents_follow(cx);
        if self.origin.has_asked
            && let Some(folder) = &self.folder
        {
            folder.look(self.look.clone());
        }
        cx.notify();
    }

    /// Asks for the view again, after it was forgotten or a rule changed.
    pub(super) fn find_view_again(&mut self) {
        self.origin = Origin::default();
        if let Some(folder) = &self.folder {
            folder.find_view();
        }
    }

    /// The user changed the view. It is remembered for this folder, or `change` makes it the view of all folders.
    /// Photos forget it.
    pub(super) fn view_changed(&mut self, change: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        if self.is_gallery() {
            return;
        }
        if self.seen.remember_views {
            self.origin.source = Some(ViewSource::Own);
            self.saver = None;
            self.remember(Some(self.now()), cx);
        } else if !self.is_split {
            // Of two side by side, each keeps its own.
            change_settings(change, cx);
        }
    }

    /// The same for what changes many times in a row.
    pub(super) fn view_changes(&mut self, cx: &mut Context<Self>) {
        if self.is_gallery() {
            return cx.notify();
        }
        if self.seen.remember_views {
            self.origin.source = Some(ViewSource::Own);
        }
        self.saver = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RESTED).await;
            // Closing the pane drops this task, so the view is still here.
            let _ = this.update(cx, Self::save_rested);
        }));
        cx.notify();
    }

    /// Saves what still waits for a rest, because this folder is about to close.
    pub(super) fn save_now(&mut self, cx: &mut App) {
        if self.saver.take().is_none() {
            return;
        }
        if self.seen.remember_views {
            self.remember(Some(self.now()), cx);
        } else {
            let icons = self.icon_size.round() as u16;
            change_settings(move |settings| settings.icon_size = icons, cx);
        }
    }

    fn save_rested(&mut self, cx: &mut Context<Self>) {
        self.save_now(cx);
    }

    /// How the folder looks now.
    fn now(&self) -> View {
        let order = self.look.order;
        View {
            view_as: self.view_as,
            icon_size: self.icon_size.round() as u16,
            sort_by: order.by,
            sort_descending: order.descending,
            then: order.then,
            folders_first: order.folders_first,
            group_by: self.look.group,
            folded: self.look.folded.clone(),
            columns: self.columns.to_save(),
        }
    }

    fn remember(&self, view: Option<View>, cx: &mut App) {
        let Ok(saved) = Backend::engine(cx).views.remember(&self.place, view) else {
            return window::tell("window.busy", cx);
        };
        cx.spawn(async move |cx| {
            if let Some(code) = saved.next().await {
                cx.update(|cx| window::tell(window::view_problem(code), cx));
            }
        })
        .detach();
    }

    /// Uses the view of this folder for others too, or takes that back. False when it is another action.
    pub(super) fn view_action(&mut self, action: ActionId, cx: &mut Context<Self>) -> bool {
        let Place::Folder(folder) = &self.place else { return false };
        let rule = match action {
            ActionId::ViewBelow => match folder.to_str() {
                Some(folder) => Some(Applies::Path(folder.to_owned())),
                None => {
                    // The settings file is text, and this name is not.
                    window::tell("files.view.no_rule", cx);
                    return true;
                }
            },
            ActionId::ViewSameContent => match self.origin.content {
                Some(kind) => Some(Applies::Content(kind)),
                None => {
                    window::tell("files.view.mixed", cx);
                    return true;
                }
            },
            ActionId::ViewEverywhere | ActionId::ResetView => None,
            _ => return false,
        };
        let view = self.now();
        let source = self.origin.source.clone();
        // From now on the rule says it. Views that other folders have of their own stay.
        self.saver = None;
        self.remember(None, cx);
        match (action, rule, source) {
            (_, Some(applies), _) => {
                change_settings(move |settings| settings.set_view_rule(ViewRule { applies, view }), cx);
            }
            (ActionId::ViewEverywhere, _, _) => {
                change_settings(move |settings| settings.set_usual_view(&view), cx);
            }
            (_, _, Some(ViewSource::Rule(applies))) => {
                change_settings(move |settings| settings.forget_view_rule(&applies), cx);
            }
            _ => {}
        }
        self.find_view_again();
        true
    }
}
