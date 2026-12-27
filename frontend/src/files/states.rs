//! What is shown instead of rows: loading, empty and errors, and short notes.

use backend_core::{actions::ActionId, items::ItemPath, navigation::Place, settings::Settings};
use gpui::{
    AnyElement, App, AppContext, Context, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::button::{Button, ButtonVariants};

use super::FolderView;
use crate::{
    app::Command,
    ui::{
        icons::{folder, icon},
        text::t,
        theme::colors,
    },
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Loading { is_slow: bool },
    Ready,
    Failed { code: &'static str, above: Option<ItemPath> },
}

/// One line below the list.
pub fn note(text: &'static str, cx: &App) -> impl IntoElement + use<> {
    let colors = colors(cx);
    div()
        .id("note")
        .role(Role::Status)
        .aria_label(text)
        .flex_none()
        .px(px(16.))
        .py(px(7.))
        .border_t_1()
        .border_color(colors.line)
        .text_size(px(12.5))
        .text_color(colors.muted)
        .child(text)
}

impl FolderView {
    /// `None` when there are rows to draw.
    pub(super) fn message(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if let State::Failed { code, above } = &self.state {
            return Some(self.failure(code, above.clone(), cx));
        }
        if !self.rows.visible.is_empty() {
            return None;
        }
        let text = match self.state {
            State::Loading { is_slow } => is_slow.then_some("files.loading")?,
            _ if self.rows.filtered_out > 0 => "files.empty.filter",
            _ if !self.rows.items.is_empty() => "files.empty.hidden",
            _ if self.place == Place::RecycleBin => "files.empty.bin",
            _ => "files.empty.folder",
        };
        let clear = (text == "files.empty.filter").then(|| {
            Button::new("clear-filter")
                .outline()
                .label(t("files.filter.clear"))
                .on_click(cx.listener(|this, _, window, cx| this.close_filter(window, cx)))
        });
        Some(card(folder(px(48.), cx).into_any_element(), text, None, cx).children(clear).into_any_element())
    }

    fn failure(&self, code: &str, above: Option<ItemPath>, cx: &mut Context<Self>) -> AnyElement {
        let text = match code {
            "access_denied" => "files.error.access_denied",
            "not_found" => "files.error.not_found",
            "not_a_folder" => "files.error.not_a_folder",
            "bad_path" => "files.error.bad_path",
            "drive_gone" => "files.error.drive_gone",
            "network" => "files.error.network",
            _ => "files.error.other",
        };
        let place = match &self.place {
            Place::Folder(folder) => Some(folder.display().to_string()),
            _ => None,
        };
        let sign = icon("close", px(36.)).text_color(colors(cx).danger).into_any_element();
        let mut buttons = div().flex().gap(px(8.)).child(
            Button::new("retry")
                .primary()
                .label(t("files.retry"))
                .on_click(cx.listener(|this, _, window, cx| this.load(window, cx))),
        );
        if let Some(above) = above {
            buttons = buttons.child(Button::new("above").outline().label(t("files.go_above")).on_click(
                cx.listener(move |this, _, window, cx| this.ask(Command::Go(Place::Folder(above.clone())), window, cx)),
            ));
        }
        card(sign, text, place, cx).child(buttons).into_any_element()
    }

    /// F5: a folder on screen is read again in place, and one that failed is tried anew.
    pub(super) fn refresh(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        match &self.folder {
            Some(folder) => folder.refresh(),
            None => self.load(window, cx),
        }
    }

    /// Shows or hides hidden files, system files or name endings.
    pub(super) fn toggle(&mut self, action: ActionId, window: &mut gpui::Window, cx: &mut Context<Self>) {
        match action {
            ActionId::ShowHidden => {
                self.look.show.hidden = !self.look.show.hidden;
                let hidden = self.look.show.hidden;
                self.save(move |settings| settings.show_hidden = hidden, window, cx);
            }
            ActionId::ShowSystem => self.look.show.system = !self.look.show.system,
            _ => {
                // Only the drawn names change, not the rows.
                self.endings = !self.endings;
                return cx.notify();
            }
        }
        self.look_again(cx);
    }

    /// Divides the folder by when things were last changed, or no longer.
    pub(super) fn toggle_groups(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let is_grouped = !self.look.is_grouped;
        self.look.is_grouped = is_grouped;
        self.save(move |settings| settings.group_by_date = is_grouped, window, cx);
        self.look_again(cx);
    }

    fn save(
        &self,
        change: impl FnOnce(&mut Settings) + Send + 'static,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let settings = crate::app::Backend::engine(cx).settings;
        let saved = cx.background_spawn(async move { settings.change(change) });
        cx.spawn_in(window, async move |this, cx| {
            if saved.await.is_err() {
                // The pane may be closed by now.
                let _ = this.update_in(cx, |this, window, cx| {
                    this.ask(Command::Tell("files.error.settings"), window, cx);
                });
            }
        })
        .detach();
    }
}

fn card(sign: AnyElement, text: &'static str, place: Option<String>, cx: &App) -> gpui::Stateful<gpui::Div> {
    let colors = colors(cx);
    div()
        .id("message")
        .role(Role::Status)
        .aria_label(t(text))
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(14.))
        .p(px(24.))
        .overflow_y_scroll()
        .child(sign)
        .child(div().max_w(px(420.)).text_center().text_size(px(15.)).child(t(text)))
        .children(
            place.map(|place| {
                div().max_w(px(420.)).text_center().text_size(px(13.)).text_color(colors.muted).child(place)
            }),
        )
}
