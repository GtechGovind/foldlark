//! What is shown instead of rows: an empty folder and errors. And short notes below the rows.

use backend_core::{
    actions::ActionId,
    items::ItemPath,
    navigation::{Place, split_remote},
};
use backend_engine::archives::{is_archive, may_be_inside};
use gpui::{
    AnyElement, App, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    Stateful, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use gpui_component::button::Button;

use crate::files::{FolderView, sizes::SIDE};
use crate::{
    app::{Arrive, Command},
    tools,
    transfers::{error, is_about_archives},
    ui::{
        controls::{component_icon, text_button},
        icons::icon,
        servers::server_problem,
        text::{t, t_with},
        theme::{colors, letters},
    },
};

/// Below this height a message leaves out its sign.
const LOW: f32 = 220.;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// Whole seconds since the placeholders came. `None` in the first moment, when nothing is shown.
    Loading {
        waited: Option<u64>,
    },
    Ready,
    Failed {
        code: &'static str,
        above: Option<ItemPath>,
    },
}

impl FolderView {
    /// One line below the list.
    pub(in crate::files) fn note(&self, text: &'static str, cx: &App) -> impl IntoElement + use<> {
        div()
            .id("note")
            .role(Role::Status)
            .aria_label(t(text))
            .flex_none()
            .px(px(self.edge() + SIDE))
            .py(px(10.))
            .text_size(px(self.text - 1.))
            .text_color(colors(cx).muted)
            .child(t(text))
    }

    /// Whether a message takes the place of the rows. The column names go with them.
    pub(in crate::files) fn has_message(&self) -> bool {
        match self.state {
            State::Loading { .. } => self.is_slow() && self.rows.items.is_empty(),
            State::Ready => self.rows.visible.is_empty() && self.rows.groups.is_empty(),
            State::Failed { .. } => !self.rows.is_last_known,
        }
    }

    pub(in crate::files) fn message(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.has_message() {
            return None;
        }
        Some(match &self.state {
            State::Loading { .. } => self.slow_place(cx),
            State::Ready => self.nothing(cx),
            State::Failed { code, above } => self.failure(code, above.clone(), cx),
        })
    }

    fn nothing(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.rows.filtered_out > 0 {
            let clear = text_button("clear-filter", t("files.filter.clear"), false, cx);
            let clear = clear.on_click(cx.listener(|this, _, window, cx| this.close_filter(window, cx)));
            let text = t_with("files.empty.filter", &self.look.filter);
            return self.card("filter-off", text, cx).child(buttons([clear])).into_any_element();
        }
        if !self.rows.items.is_empty() {
            return self.card("folder", t("files.empty.hidden"), cx).into_any_element();
        }
        if let Place::List(list) = &self.place {
            return self.card(tools::icon_of_listed(list), t(tools::empty(list, cx)), cx).into_any_element();
        }
        if self.is_read_only() {
            return self.card("zip", t("files.empty.archive"), cx).into_any_element();
        }
        let ask = |action| {
            cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, window: &mut Window, cx| {
                this.ask(Command::Action(action), window, cx);
            })
        };
        if self.place == Place::RecycleBin {
            return self.card("trash", t("files.empty.bin"), cx).into_any_element();
        }
        if self.is_gallery() {
            let import = text_button("import", t("action.import_photos"), true, cx).icon(component_icon("download"));
            let import = import.debug_selector(|| "import-photos".into());
            let folders = text_button("photo-folders", t("files.photos.folders"), false, cx);
            let folders = folders.icon(component_icon("folder")).on_click(cx.listener(|this, _, window, cx| {
                this.choose_photo_folders(window, cx);
            }));
            let both = [import.on_click(ask(ActionId::ImportPhotos)), folders];
            return self.card("image", t("files.empty.photos"), cx).child(buttons(both)).into_any_element();
        }
        let new = text_button("new-folder", t("files.empty.new"), true, cx).icon(component_icon("plus"));
        let paste = text_button("paste", t("files.empty.paste"), false, cx).icon(component_icon("paste"));
        let both = [new.on_click(ask(ActionId::NewFolder)), paste.on_click(ask(ActionId::Paste))];
        self.card("folder", t("files.empty.folder"), cx).child(buttons(both)).into_any_element()
    }

    fn failure(&self, code: &str, above: Option<ItemPath>, cx: &mut Context<Self>) -> AnyElement {
        let (sign, text) = match code {
            "access_denied" => ("lock", "files.error.access_denied"),
            "not_found" => ("link-off", "files.error.not_found"),
            "not_a_folder" => ("link-off", "files.error.not_a_folder"),
            "bad_path" => ("link-off", "files.error.bad_path"),
            "drive_gone" => ("unplugged", "files.error.drive_gone"),
            "network" => ("unplugged", "files.error.network"),
            "list_removed" => return self.card("tag", t("tools.list_removed"), cx).into_any_element(),
            "timeout" => ("unplugged", "files.error.timeout"),
            "sign_in" => ("lock", "files.error.sign_in"),
            "locked" => ("lock", "files.error.locked"),
            "stopped" => ("folder", "files.error.stopped"),
            _ => ("link-off", "files.error.other"),
        };
        let is_archive = is_about_archives(code);
        let (sign, text) = if is_archive { ("zip", error(code)) } else { (sign, t(text)) };
        let text = server_problem(code).unwrap_or(text);
        let place = match &self.place {
            Place::Folder(folder) => Some(folder.display().to_string()),
            _ => None,
        };
        let server = match &self.place {
            Place::Folder(folder) => split_remote(folder).map(|(name, _)| (name, folder.clone())),
            _ => None,
        };
        // Signing in may need an answer of the user, and then this folder is tried again.
        let server_sign_in = server.filter(|_| server_problem(code).is_some()).map(|(name, folder)| {
            let label = if code == "unknown_server" { "servers.add_again" } else { "servers.sign_in" };
            let button = text_button("sign-in", t(label), true, cx).debug_selector(|| "sign-in".into());
            button.icon(component_icon("network")).on_click(cx.listener(move |this, _, window, cx| {
                let then = Arrive::At(folder.clone());
                this.ask(Command::OpenServer { name: name.clone(), then }, window, cx);
            }))
        });
        let retry = text_button("retry", t("files.retry"), false, cx).icon(component_icon("refresh"));
        let retry = retry.on_click(cx.listener(|this, _, window, cx| {
            this.load(window, cx);
            this.focus(window, cx);
        }));
        let sign_in = (code == "sign_in").then(|| {
            let sign_in = text_button("sign-in", t("servers.sign_in"), true, cx);
            sign_in.on_click(cx.listener(|this, _, window, cx| this.sign_in(window, cx)))
        });
        let sign_in = server_sign_in.or(sign_in);
        let unlock = (code == "locked").then(|| {
            let unlock = text_button("unlock", t("files.unlock"), true, cx).debug_selector(|| "unlock".into());
            unlock.on_click(cx.listener(|this, _, window, cx| this.unlock(window, cx)))
        });
        let up = above.map(|above| {
            let up = text_button("above", t("files.go_above"), false, cx).icon(component_icon("up"));
            up.on_click(cx.listener(move |this, _, window, cx| {
                this.ask(Command::Go(Place::Folder(above.clone())), window, cx);
            }))
        });
        let path = place.map(|place| {
            div().max_w(px(420.)).text_center().text_size(px(self.text)).text_color(colors(cx).muted).child(place)
        });
        // Another app may know more about it.
        let other = self.failed_archive().filter(|_| is_archive).map(|archive| {
            let other = text_button("other-app", t("files.open_with"), false, cx).icon(component_icon("window"));
            other.on_click(cx.listener(move |this, _, window, cx| {
                this.ask(Command::OpenWith(archive.clone()), window, cx);
            }))
        });
        let all = sign_in.into_iter().chain(unlock).chain([retry]).chain(other).chain(up);
        self.card(sign, text, cx).children(path).child(buttons(all)).into_any_element()
    }

    /// The archive that could not be opened, when it is a file on the disk.
    pub(in crate::files) fn failed_archive(&self) -> Option<ItemPath> {
        let Place::Folder(folder) = &self.place else { return None };
        (is_archive(folder) && !folder.parent().is_some_and(may_be_inside)).then(|| folder.clone())
    }

    /// Reads a folder anew that could not be shown, now that something has changed about it.
    pub fn try_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.state, State::Failed { .. }) {
            self.load(window, cx);
        }
    }

    /// F5: a folder on screen is read again in place, and one that failed is tried anew.
    pub(in crate::files) fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.folder {
            Some(folder) => folder.refresh(),
            None => self.load(window, cx),
        }
    }

    /// A sign and a sentence in the middle of the sheet. A low pane has room only for the sentence.
    fn card(&self, sign: &'static str, text: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
        let text = text.into();
        let is_low = self.height < LOW;
        div()
            .id("message")
            .role(Role::Status)
            .aria_label(text.clone())
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .map(|card| if is_low { card.pt(px(12.)) } else { card.justify_center().pb(px(36.)) })
            .gap(px(10.))
            .px(px(24.))
            .overflow_y_scroll()
            .when(!is_low, |card| card.child(icon(sign, px(40.)).text_color(colors(cx).muted)))
            .child(
                div()
                    .max_w(px(300.))
                    .text_center()
                    .text_size(letters(16., cx))
                    .font_weight(FontWeight(640.))
                    .child(text),
            )
    }
}

fn buttons(all: impl IntoIterator<Item = Button>) -> Div {
    div().flex().flex_wrap().justify_center().gap(px(10.)).mt(px(8.)).children(all)
}
