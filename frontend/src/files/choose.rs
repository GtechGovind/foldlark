//! The list of everything a column can show: ours, and all details that Windows knows.

use std::ops::Range;

use backend_core::settings::ColumnId;
use gpui::{
    AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, Role,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::FluentBuilder, px,
    uniform_list,
};
use gpui_component::{
    WindowExt,
    input::{Input, InputEvent, InputState},
};

use super::{
    FolderView,
    draw::{columns::column_label, properties},
};
use crate::{
    transfers::parts::{sheet, text},
    ui::{
        controls::{pressable, quiet, text_button},
        icons::icon,
        text::t,
        theme::{colors, letters},
        touch,
    },
};

const WIDTH: f32 = 420.;
const HEIGHT: f32 = 360.;
const LINE: f32 = 36.;

struct Chooser {
    folder: Entity<FolderView>,
    filter: Entity<InputState>,
    /// What the filter leaves over. The ones that Windows knows come when it has named them.
    found: Vec<(ColumnId, SharedString)>,
    _changes: [Subscription; 2],
}

/// Asks which columns `folder` shows. Each press counts at once.
pub fn choose_columns(folder: Entity<FolderView>, window: &mut Window, cx: &mut gpui::App) {
    let chooser = cx.new(|cx| Chooser::new(folder, window, cx));
    let filter = chooser.read(cx).filter.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let title = text("columns-title", t("files.columns.choose"));
        let title = title.pb(px(14.)).text_size(letters(20., cx)).font_weight(FontWeight(680.));
        sheet(dialog, WIDTH, 24., t("files.columns.choose"), div().child(title).child(chooser.clone()), cx).centered()
    });
    filter.update(cx, |filter, cx| filter.focus(window, cx));
}

impl Chooser {
    fn new(folder: Entity<FolderView>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder(t("files.columns.filter")));
        let typed = cx.subscribe(&filter, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.find(cx);
            }
        });
        let named = properties::when_named(cx, Self::find);
        let mut chooser = Self { folder, filter, found: Vec::new(), _changes: [typed, named] };
        chooser.find(cx);
        chooser
    }

    /// Ours first, then those of Windows by their labels.
    fn find(&mut self, cx: &mut Context<Self>) {
        let wanted = self.filter.read(cx).value().trim().to_lowercase();
        let ours = [ColumnId::Type, ColumnId::Date, ColumnId::Size, ColumnId::Checksum, ColumnId::Git];
        let mut all: Vec<_> = ours.into_iter().map(|id| (column_label(&id, cx), id)).collect();
        let theirs = properties::all(cx);
        all.extend(theirs.iter().map(|one| (SharedString::new(&*one.label), ColumnId::Property(one.name.clone()))));
        all.retain(|(label, _)| label.to_lowercase().contains(&wanted));
        self.found = all.into_iter().map(|(label, id)| (id, label)).collect();
        cx.notify();
    }

    fn lines(&self, lines: Range<usize>, cx: &mut Context<Self>) -> Vec<impl IntoElement + use<>> {
        let raised = quiet(cx);
        let accent = colors(cx).accent_text;
        let lines = lines.filter_map(|at| Some((at, self.found.get(at)?)));
        let line = |(at, (id, label)): (usize, &(ColumnId, SharedString))| {
            let is_shown = self.folder.read(cx).shows_column(id);
            let (id, folder) = (id.clone(), self.folder.clone());
            pressable(("choose-column", at), label.clone(), cx)
                .debug_selector(move || format!("choose-column-{at}"))
                .role(Role::CheckBox)
                .aria_toggled(is_shown.into())
                .h(px(touch::target(LINE)))
                .w_full()
                .px(px(10.))
                .gap(px(10.))
                .rounded(px(9.))
                .cursor_pointer()
                .hover(move |line| line.bg(raised))
                .child(
                    div()
                        .size(px(18.))
                        .flex_none()
                        .when(is_shown, |sign| sign.child(icon("check", px(18.)).text_color(accent))),
                )
                .child(div().flex_1().min_w_0().truncate().child(label.clone()))
                .on_click(move |_, _, cx| folder.update(cx, |folder, cx| folder.show_column(&id, !is_shown, cx)))
        };
        lines.map(line).collect()
    }
}

impl Render for Chooser {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let quiet = quiet(cx);
        let list = uniform_list(
            "all-columns",
            self.found.len(),
            cx.processor(|this, lines: Range<usize>, _, cx| this.lines(lines, cx)),
        );
        let done = text_button("columns-done", t("files.columns.done"), true, cx);
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(div().px(px(6.)).rounded(px(11.)).bg(quiet).child(
                Input::new(&self.filter).aria_label(t("files.columns.filter")).appearance(false).cleanable(true),
            ))
            .child(list.h(px(HEIGHT)))
            .child(div().flex().justify_end().child(done.on_click(|_, window, cx| window.close_dialog(cx))))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/files/choose.rs"]
mod tests;
