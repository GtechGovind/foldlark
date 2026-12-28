//! Makes many pictures smaller, turns them, or gives them another kind.

use backend_core::{
    items::ItemPath,
    operations::pictures::{PictureChange, PictureFormat, Turn},
};
use gpui::{
    App, Context, FocusHandle, InteractiveElement, IntoElement, ParentElement, Render, Role,
    StatefulInteractiveElement, Styled, Subscription, Window, div, px,
};
use gpui_component::Disableable;

use super::{
    cover::on_escape,
    page::{head, labelled, part_title},
};
use crate::{
    app::{Command, FileWork, Run},
    ui::{
        controls::{choice, icon_button, switch, text_button},
        text::{number, t, t_with},
        theme::{colors, letters},
    },
};

pub struct Pictures {
    run: Run,
    focus: FocusHandle,
    items: Vec<ItemPath>,
    pub(super) change: PictureChange,
    /// The new ones take the place of the old ones, which go to the Recycle Bin.
    pub(super) replace: bool,
    _escape: Subscription,
}

impl Pictures {
    pub fn new(items: Vec<ItemPath>, run: Run, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let escape = on_escape(&focus, cx, |page, window, cx| (page.run)(Command::CloseCover, window, cx));
        Self { run, focus, items, change: PictureChange::default(), replace: false, _escape: escape }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.focus.focus(window, cx);
    }

    pub(super) fn can_start(&self) -> bool {
        self.change != PictureChange::default()
    }

    /// The progress and what failed show like for every other work, so the page is done.
    pub(super) fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.can_start() {
            let work = FileWork::Pictures { items: self.items.clone(), change: self.change, replace: self.replace };
            (self.run)(Command::Work(work), window, cx);
            (self.run)(Command::CloseCover, window, cx);
        }
    }
}

impl Render for Pictures {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = match self.items.len() {
            1 => t("tools.pictures.one").to_owned(),
            many => t_with("tools.pictures.many", number(many)),
        };
        /// Hands a new value to the page, if it is still open.
        macro_rules! set {
            ($($field:ident).+) => {{
                let page = cx.weak_entity();
                move |value, _: &mut Window, cx: &mut App| {
                    let _ = page.update(cx, |page, cx| {
                        page.$($field).+ = value;
                        cx.notify();
                    });
                }
            }};
        }
        let sizes = [
            (None, "tools.pictures.keep"),
            (Some(3840), "tools.pictures.size.3840"),
            (Some(1920), "tools.pictures.size.1920"),
            (Some(1080), "tools.pictures.size.1080"),
        ];
        let formats = [
            (None, "tools.pictures.keep"),
            (Some(PictureFormat::Jpeg), "tools.pictures.format.jpeg"),
            (Some(PictureFormat::Png), "tools.pictures.format.png"),
            (Some(PictureFormat::Tiff), "tools.pictures.format.tiff"),
        ];
        let turns = [
            (Turn::None, "tools.pictures.keep"),
            (Turn::Right, "tools.pictures.turn.right"),
            (Turn::Half, "tools.pictures.turn.half"),
            (Turn::Left, "tools.pictures.turn.left"),
        ];
        let part = |title, control: gpui::AnyElement, cx: &App| {
            div().flex().flex_none().flex_col().items_start().gap(px(8.)).child(part_title(t(title), cx)).child(control)
        };
        let size = choice("tools.pictures.size", self.change.longest, sizes, set!(change.longest), cx);
        let format = choice("tools.pictures.format", self.change.format, formats, set!(change.format), cx);
        let turn = choice("tools.pictures.turn", self.change.turn, turns, set!(change.turn), cx);
        let clean =
            switch("tools.pictures.without_details", self.change.without_details, set!(change.without_details), cx);
        let replace = switch("tools.pictures.replace", self.replace, set!(replace), cx);
        let start = text_button("pictures-start", t("tools.pictures.start"), true, cx)
            .disabled(!self.can_start())
            .on_click(cx.listener(|page, _, window, cx| page.start(window, cx)));
        let close = icon_button("tool-close", "close", t("tools.close"))
            .on_click(cx.listener(|page, _, window, cx| (page.run)(Command::CloseCover, window, cx)));
        div()
            .id("pictures")
            .role(Role::Main)
            .aria_label(title.clone())
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .text_color(colors(cx).text)
            .child(head(title, vec![start.into_any_element(), close.into_any_element()], cx))
            .child(
                div().id("pictures-choices").flex_1().min_h_0().overflow_y_scroll().child(
                    div()
                        .w_full()
                        .max_w(letters(620., cx))
                        .mx_auto()
                        .flex()
                        .flex_col()
                        .gap(px(18.))
                        .px(px(24.))
                        .py(px(18.))
                        .child(part("tools.pictures.size", size.into_any_element(), cx))
                        .child(part("tools.pictures.format", format.into_any_element(), cx))
                        .child(part("tools.pictures.turn", turn.into_any_element(), cx))
                        .child(labelled("tools.pictures.without_details", clean))
                        .child(labelled("tools.pictures.replace", replace)),
                ),
            )
    }
}
