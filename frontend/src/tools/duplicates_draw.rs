//! How the page for duplicates looks.

use std::{ops::Range, time::SystemTime};

use backend_core::operations::duplicates::Keep;
use backend_engine::duplicates::{Finding, LeftOut};
use gpui::{
    AnyElement, Context, FocusHandle, Focusable, FontWeight, IntoElement, Render, SharedString, Task, Window, div,
    prelude::*, px, relative,
};
use gpui_component::Disableable;

use super::{
    count,
    duplicates::{DuplicatesView, Line, State, Sum},
    page::{self, foot, message, pane_head, pick, progress, worded},
    rows::line_height,
};
use crate::{
    app::Backend,
    files::file_icon,
    home::words::{name, place, when},
    ui::{
        controls::{component_icon, icon_button, text_button},
        icons::icon,
        text::{number, size, t, t_with},
        theme::{colors, letters},
    },
};

const KEEP: [(Keep, &str); 4] = [
    (Keep::All, "tools.keep.all"),
    (Keep::Newest, "tools.keep.newest"),
    (Keep::Oldest, "tools.keep.oldest"),
    (Keep::ShortestPath, "tools.keep.shortest"),
];

impl DuplicatesView {
    fn draw_lines(&mut self, lines: Range<usize>, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let now = SystemTime::now();
        let draw = |at: usize| match *self.lines.get(at)? {
            Line::Title(group) => Some(self.title(group, cx)),
            Line::File(group, file) => self.file(at, group, file, now, window, cx),
        };
        lines.filter_map(draw).collect()
    }

    fn title(&self, group: usize, cx: &Context<Self>) -> AnyElement {
        let copies = &self.copies[group];
        let says =
            t_with("tools.duplicates.group", number(copies.files().count())).replacen("{}", &size(copies.size), 1);
        div()
            .h(line_height(cx))
            .flex()
            .items_end()
            .px(px(14.))
            .pb(px(6.))
            .font_weight(FontWeight(640.))
            .text_color(colors(cx).muted)
            .child(says)
            .into_any_element()
    }

    fn file(
        &self,
        at: usize,
        group: usize,
        file: usize,
        now: SystemTime,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (file, goes) = self.copies.get(group)?.files().nth(file)?;
        let colors = colors(cx);
        let fate = t(if goes { "tools.duplicates.goes" } else { "tools.duplicates.stays" });
        // From the folder on that the page is about.
        let folder = place(&file.path.strip_prefix(&self.folder).unwrap_or(&file.path).to_path_buf());
        let title = name(&file.path);
        let changed = when(file.modified, now, Backend::engine(cx).files.clock_offset());
        let is_wide = self.rows.are_wide();
        let folder_text = div().truncate().text_color(colors.muted).child(folder.clone());
        let names = div().flex_1().min_w_0();
        let names = if is_wide {
            let title = div().flex_none().max_w(relative(0.6)).truncate().child(title.clone());
            names.flex().gap(px(12.)).child(title).child(folder_text.flex_1().min_w_0())
        } else {
            let folder_text = folder_text.text_size(letters(12.5, cx));
            names.line_height(relative(1.3)).child(div().truncate().child(title.clone())).child(folder_text)
        };
        let line = self
            .rows
            .line(at, format!("{title}, {fate}, {folder}, {changed}"), goes, window, cx)
            .cursor_pointer()
            .child(
                div()
                    .size(px(22.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(7.))
                    .border_2()
                    .border_color(if goes { colors.accent } else { colors.muted })
                    .when(goes, |sign| {
                        sign.bg(colors.accent).child(icon("check", px(16.)).text_color(colors.on_accent))
                    }),
            )
            .child(file_icon(&file.path, 24., cx))
            .child(names)
            .child(div().flex_none().text_color(colors.muted).child(changed))
            .when(is_wide && self.sum.going > 0, |line| {
                let fate = goes.then_some(fate);
                line.child(div().w(px(56.)).flex_none().text_right().font_weight(FontWeight(600.)).children(fate))
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.rows.focus.focus(window, cx);
                this.toggle(at, window, cx);
            }));
        Some(line.into_any_element())
    }

    fn body(&self, cx: &mut Context<Self>) -> AnyElement {
        let again = || text_button("tool-again", t("tools.look_again"), false, cx).icon(component_icon("refresh"));
        match &self.state {
            State::Looking(finding) => {
                let stop = text_button("tool-stop", t("tools.stop"), false, cx)
                    .debug_selector(|| "tool-stop".into())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this._work = Task::ready(());
                        this.state = State::Stopped;
                        cx.notify();
                    }));
                let (says, part) = match finding {
                    Some(Finding::Comparing { done, total }) => {
                        let part = *done as f64 / (*total).max(1) as f64;
                        let says = t_with("tools.duplicates.comparing", size(*done)).replacen("{}", &size(*total), 1);
                        (says, Some(part as f32))
                    }
                    Some(Finding::Looking(files)) => {
                        (t_with("tools.duplicates.looking_at", number(*files as usize)), None)
                    }
                    _ => (t("tools.duplicates.looking").into(), None),
                };
                progress(says, part, stop, cx).into_any_element()
            }
            State::Stopped => {
                let again = again().on_click(cx.listener(|this, _, _, cx| this.look(cx)));
                message("copy", t("tools.stopped"), vec![again], cx).into_any_element()
            }
            State::Ready(left_out) if self.copies.is_empty() => {
                let again = again().on_click(cx.listener(|this, _, _, cx| this.look(cx)));
                message("check", t("tools.duplicates.none"), vec![again], cx)
                    .children(left_out_line(left_out).map(|line| div().text_color(colors(cx).muted).child(line)))
                    .into_any_element()
            }
            State::Ready(_) => {
                let list = self.rows.list(t("tools.duplicates"), self.lines.len(), Self::draw_lines, cx);
                list.px(page::beside_lines(self.is_alone)).into_any_element()
            }
        }
    }

    fn foot(&self, left_out: &LeftOut, cx: &mut Context<Self>) -> AnyElement {
        let Sum { going, freed, wasted } = self.sum;
        let mut says = if going == 0 {
            t_with("tools.duplicates.wasted", size(wasted))
        } else {
            t_with("tools.duplicates.sum", count(going)).replacen("{}", &size(freed), 1)
        };
        if let Some(line) = left_out_line(left_out) {
            says = format!("{says} {line}");
        }
        let remove = text_button("tool-run", t("tools.duplicates.remove"), true, cx)
            .debug_selector(|| "tool-run".into())
            .disabled(going == 0)
            .on_click(cx.listener(|this, _, window, cx| this.remove(window, cx)));
        foot(self.is_alone, says, vec![remove]).into_any_element()
    }
}

/// What was not compared, when there is something.
fn left_out_line(left_out: &LeftOut) -> Option<String> {
    let cloud = (left_out.cloud > 0).then(|| t_with("tools.duplicates.cloud", number(left_out.cloud as usize)));
    let unreadable =
        (left_out.unreadable > 0).then(|| t_with("tools.duplicates.unreadable", number(left_out.unreadable as usize)));
    let lines: Vec<String> = [cloud, unreadable].into_iter().flatten().collect();
    (!lines.is_empty()).then(|| lines.join(" "))
}

impl Focusable for DuplicatesView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.rows.focus.clone()
    }
}

impl Render for DuplicatesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let mut buttons = Vec::new();
        if !self.copies.is_empty() {
            let change =
                move |keep, _: &mut Window, cx: &mut gpui::App| view.update(cx, |this, cx| this.choose(keep, cx));
            buttons.push(pick(self.is_alone, "tools.keep", self.keep, worded(&KEEP), change, &self.run, cx));
        }
        buttons.push(
            icon_button("tool-refresh", "refresh", t("tools.look_again"))
                .on_click(cx.listener(|this, _, _, cx| this.look(cx)))
                .into_any_element(),
        );
        let has_list = matches!(self.state, State::Ready(_)) && !self.copies.is_empty();
        let about: SharedString = page::file_name(&self.folder).into();
        let foot = match self.state {
            State::Ready(left_out) if !self.copies.is_empty() => Some(self.foot(&left_out, cx)),
            _ => None,
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .text_color(colors(cx).text)
            .on_key_down(cx.listener(Self::key))
            // Without the list the page itself has the keyboard, so that every shortcut still works.
            .when(!has_list, |page| page.track_focus(&self.rows.focus))
            .child(pane_head(self.is_alone, t("tools.duplicates"), Some(about), buttons, cx))
            .child(self.body(cx))
            .children(foot)
    }
}
