//! How the page with checksums looks.

use std::ops::Range;

use backend_engine::checksums::{HashKind, Sum};
use gpui::{
    AnyElement, App, Context, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, Role,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, uniform_list,
};
use gpui_component::{Disableable, input::Input, live_region::LiveRegion, scroll::Scrollbar};

use super::{
    Checksums,
    checksums::{Match, State, Work, why},
    page::{head, list_box, part_title, row_for},
};
use crate::{
    app::Command,
    ui::{
        controls::{choice, component_icon, field, icon_button, text_button},
        icons::icon,
        text::{t, t_with},
        theme::{MONO, colors, letters, sizes},
    },
};

impl Render for Checksums {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let wanted = self.wanted(cx);
        let (title, status) = (self.title(), self.status(wanted.as_deref()));
        let failed = matches!(self.state, State::Failed(_));
        let is_empty = self.state == State::Ready && self.files.is_empty();
        let spoken = if self.state == State::Reading { t("tools.sums.now").into() } else { status.clone() };
        div()
            .id("checksums")
            .role(Role::Main)
            .aria_label(title.clone())
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .text_color(colors(cx).text)
            .child(head(title, self.buttons(cx), cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .px(px(24.))
                    .pb(px(18.))
                    .when(matches!(self.work, Work::Make(_)), |body| body.child(self.choices(cx)))
                    .child(
                        div().flex().flex_none().gap(px(14.)).child(part_title(t("tools.sums.files"), cx)).child(
                            div()
                                .text_size(letters(13., cx))
                                .text_color(if failed { colors(cx).danger } else { colors(cx).muted })
                                .child(status),
                        ),
                    )
                    .when(is_empty, |body| body.child(t("tools.sums.empty")))
                    .when(!is_empty && !failed, |body| body.child(self.list(window, cx))),
            )
            // Not every step of the progress, which would never stop talking.
            .child(LiveRegion::new("checksums-status", spoken).absolute().size_0().overflow_hidden())
    }
}

impl Checksums {
    fn title(&self) -> String {
        match &self.work {
            Work::Make(_) => t("tools.sums").into(),
            Work::Check(list) => t_with("tools.sums.check", list.file_name().unwrap_or_default().to_string_lossy()),
        }
    }

    fn buttons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let close = icon_button("tool-close", "close", t("tools.close"))
            .on_click(cx.listener(|page, _, window, cx| (page.run)(Command::CloseCover, window, cx)));
        let mut buttons = Vec::new();
        if matches!(self.work, Work::Make(_)) {
            let copy = text_button("sums-copy", t("tools.sums.copy_all"), false, cx)
                .icon(component_icon("copy"))
                .disabled(!self.has_list())
                .on_click(cx.listener(|page, _, _, cx| page.copy_all(cx)));
            let save = text_button("sums-save", t("tools.sums.save"), true, cx)
                .disabled(!self.can_save())
                .on_click(cx.listener(|page, _, window, cx| page.save(window, cx)));
            buttons.extend([copy.into_any_element(), save.into_any_element()]);
        }
        buttons.push(close.into_any_element());
        buttons
    }

    /// The kind of checksum, and one to compare with.
    fn choices(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let kinds = [
            (HashKind::Sha256, "tools.sums.sha256"),
            (HashKind::Blake3, "tools.sums.blake3"),
            (HashKind::Md5, "tools.sums.md5"),
        ];
        let page = cx.weak_entity();
        let change = move |kind, _: &mut Window, cx: &mut App| {
            // The page may be closed by now.
            let _ = page.update(cx, |page, cx| page.set_kind(kind, cx));
        };
        let compare = Input::new(&self.compare).aria_label(t("tools.sums.compare"));
        div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap(px(14.))
            .child(choice("tools.sums.kind", self.kind, kinds, change, cx))
            .child(div().flex().flex_1().min_w(px(260.)).child(field(&self.compare, compare, cx)))
    }

    fn list(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let count = self.files.len();
        let rows = cx.processor(|page, rows: Range<usize>, _, cx| {
            let wanted = page.wanted(cx);
            rows.map(|at| page.draw_row(at, wanted.as_deref(), cx)).collect::<Vec<_>>()
        });
        list_box("sums-list", t("tools.sums.files"), count, window, cx)
            .on_key_down(cx.listener(|page, event: &KeyDownEvent, _, cx| {
                let keys = event.keystroke.modifiers;
                if event.keystroke.key == "c" && keys.control && !keys.alt && !keys.shift {
                    cx.stop_propagation();
                    page.copy_row(page.row, cx);
                } else if let Some(row) = row_for(event, page.row) {
                    cx.stop_propagation();
                    page.go_to_row(row, cx);
                }
            }))
            .child(uniform_list("sums-rows", count, rows).track_scroll(&self.scroll).size_full())
            .child(Scrollbar::vertical(&self.scroll))
    }

    fn draw_row(&self, at: usize, wanted: Option<&str>, cx: &mut Context<Self>) -> AnyElement {
        let colors = colors(cx);
        let name = self.files[at].name.to_string_lossy().into_owned();
        let sum = self.sums.get(at);
        let (text, is_hash) = match sum {
            Some(Sum::Made(hash) | Sum::Right(hash) | Sum::Wrong(hash)) => (hash.clone(), true),
            Some(Sum::None(code)) => (why(code).into(), false),
            None if at == self.sums.len() => (t("tools.sums.now").into(), false),
            None => (t("tools.sums.waiting").into(), false),
        };
        let compared = sum.map_or(Match::Unknown, |sum| self.compared(sum, wanted));
        let sign = match (compared, sum) {
            (Match::Right, _) => Some(("check-circle", colors.success, t("tools.sums.right"))),
            (Match::Wrong, _) => Some(("alert", colors.danger, t("tools.sums.wrong"))),
            (Match::Unknown, Some(Sum::None(_))) => Some(("alert", colors.danger, "")),
            _ => None,
        };
        let verdict = sign.map(|(.., verdict)| verdict).filter(|verdict| !verdict.is_empty());
        let spoken = [Some(name.as_str()), verdict, Some(text.as_str())];
        let spoken = spoken.into_iter().flatten().collect::<Vec<_>>().join(", ");
        let copy = is_hash.then(|| {
            icon_button(("copy-sum", at), "copy", t_with("tools.sums.copy", &name))
                .on_click(cx.listener(move |page, _, _, cx| page.copy_row(at, cx)))
        });
        div()
            .id(("sum", at))
            .role(Role::ListItem)
            .aria_label(spoken)
            .w_full()
            .h(px(sizes(cx).row.max(40.)))
            .flex()
            .items_center()
            .gap(px(12.))
            .pl(px(14.))
            .pr(px(10.))
            .rounded(px(11.))
            .when(at == self.row, |row| row.bg(colors.raised))
            .child(div().flex_1().min_w(px(140.)).truncate().child(name))
            .children(sign.map(|(sign, color, verdict)| {
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(6.))
                    .text_color(color)
                    .font_weight(FontWeight(600.))
                    .child(icon(sign, px(18.)).text_color(color))
                    .child(verdict)
            }))
            .child(
                // As wide as it is long, because half a checksum is of no use.
                div()
                    .min_w_0()
                    .truncate()
                    .when(is_hash, |text| text.font_family(MONO).text_size(letters(12.5, cx)))
                    .when(!is_hash, |text| text.text_color(colors.muted))
                    .child(text),
            )
            .children(copy)
            .into_any_element()
    }
}
