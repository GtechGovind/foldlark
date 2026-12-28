//! How the comparison of two folders looks.

use std::{ops::Range, path::Path, time::SystemTime};

use backend_core::{
    items::ItemKind,
    operations::{
        Stamp,
        compare::{By, Difference, Side},
    },
};
use backend_engine::compare::Comparing;
use gpui::{
    AnyElement, App, Context, Div, FocusHandle, Focusable, IntoElement, Render, Task, Window, div, prelude::*, px,
    relative,
};
use gpui_component::Disableable;

use super::{
    compare::{CompareView, State},
    page::{self, foot, message, pane_head, pick, progress, reason, worded},
};
use crate::{
    app::{Backend, Command, FileWork},
    files::file_icon,
    home::words::when,
    ui::{
        controls::{component_icon, icon_button, text_button},
        icons::{self, icon},
        text::{number, size, t, t_with},
        theme::{colors, letters},
    },
};

const BY: [(By, &str); 4] = [
    (By::Name, "tools.by.name"),
    (By::Size, "tools.by.size"),
    (By::Date, "tools.by.date"),
    (By::Content, "tools.by.content"),
];

const SHOW: [(bool, &str); 2] = [(false, "tools.show.differences"), (true, "tools.show.all")];

impl CompareView {
    fn draw_lines(&mut self, lines: Range<usize>, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        lines.filter_map(|at| Some(self.line(at, *self.shown.get(at)?, window, cx))).collect()
    }

    fn line(&self, at: usize, number: usize, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let (pair, colors) = (&self.pairs[number], colors(cx));
        let is_chosen = self.chosen.contains(&number);
        let says = t(difference(pair.difference));
        let name = pair.path.to_string_lossy().into_owned();
        let sign = icon(sign(pair.difference), px(18.)).text_color(colors.accent_text);
        let sides = [pair.left, pair.right];
        let [left, right] = sides.map(|stamp| about(stamp, cx).join(", "));
        self.rows
            .line(at, format!("{name}, {says}, {left}, {right}"), is_chosen, window, cx)
            .cursor_pointer()
            .when(is_chosen, |line| line.bg(colors.selected))
            .children(cells(
                &pair.path,
                pair.has_folder(),
                div().child(says),
                sign,
                self.rows.are_wide().then_some(sides),
                cx,
            ))
            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                this.rows.focus.focus(window, cx);
                if event.click_count() == 2 {
                    this.open(at, window, cx);
                } else {
                    this.toggle(at, cx);
                }
            }))
            .into_any_element()
    }

    fn body(&self, cx: &mut Context<Self>) -> AnyElement {
        let again = || {
            text_button("tool-again", t("tools.look_again"), false, cx)
                .debug_selector(|| "tool-again".into())
                .icon(component_icon("refresh"))
                .on_click(cx.listener(|this, _, _, cx| this.look(cx)))
        };
        match &self.state {
            State::Working(news) => {
                let stop = text_button("tool-stop", t("tools.stop"), false, cx)
                    .debug_selector(|| "tool-stop".into())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this._work = Task::ready(());
                        this.state = State::Failed("stopped");
                        cx.notify();
                    }));
                let (says, part) = match news {
                    Some(Comparing::Reading { done, total }) => {
                        let part = *done as f64 / (*total).max(1) as f64;
                        (
                            t_with("tools.duplicates.comparing", size(*done)).replacen("{}", &size(*total), 1),
                            Some(part as f32),
                        )
                    }
                    Some(Comparing::Looking(items)) => {
                        (t_with("tools.duplicates.looking_at", number(*items as usize)), None)
                    }
                    _ => (t("tools.duplicates.looking").into(), None),
                };
                progress(says, part, stop, cx).into_any_element()
            }
            State::Failed(code) => message("link-off", t(reason(code)), vec![again()], cx).into_any_element(),
            State::Ready { .. } if self.shown.is_empty() => {
                message("check", t("tools.compare.same"), vec![again()], cx).into_any_element()
            }
            State::Ready { .. } => {
                let list = self.rows.list(t("tools.compare"), self.shown.len(), Self::draw_lines, cx);
                list.px(page::beside_lines(self.is_alone)).into_any_element()
            }
        }
    }

    fn sum(&self, left_out: u64, cx: &mut Context<Self>) -> AnyElement {
        let mut says = match self.chosen.len() {
            0 => t_with("tools.compare.differences", number(self.differs)),
            chosen => t_with("tools.compare.chosen", number(chosen)),
        };
        if left_out > 0 {
            says = format!("{says} {}", t_with("tools.compare.left_out", number(left_out as usize)));
        }
        // In a split view both have to fit into one line.
        let labels = if self.is_alone {
            ["tools.compare.to_left", "tools.compare.to_right"]
        } else {
            ["tools.compare.left", "tools.compare.right"]
        };
        let button = |to: Side, id: &'static str, full: &'static str, sign: &'static str, cx: &mut Context<Self>| {
            text_button(id, t(labels[to as usize]), false, cx)
                .accessibility_label(t(full))
                .tooltip(t(full))
                .icon(component_icon(sign))
                .debug_selector(move || id.into())
                .disabled(!self.can_copy(to))
                .on_click(cx.listener(move |this, _, window, cx| {
                    (this.run)(Command::Work(FileWork::CopyPairs(this.to_copy(to))), window, cx);
                }))
        };
        let left = button(Side::Left, "tool-to-left", "tools.compare.to_left", "back", cx);
        let right = button(Side::Right, "tool-to-right", "tools.compare.to_right", "forward", cx);
        foot(self.is_alone, says, vec![left, right]).into_any_element()
    }
}

/// What a line about the same place in two folders shows: its name with what it `says` below, and `middle` between
/// the sizes and dates of both `sides`, when there is room for them.
pub fn cells(
    path: &Path,
    is_folder: bool,
    says: Div,
    middle: impl IntoElement,
    sides: Option<[Option<Stamp>; 2]>,
    cx: &App,
) -> Vec<AnyElement> {
    let picture = if is_folder { icons::folder(px(24.), cx).into_any_element() } else { file_icon(path, 24., cx) };
    let name = div()
        .debug_selector(|| "tool-name".into())
        .flex_1()
        .min_w_0()
        .line_height(relative(1.3))
        .child(div().truncate().child(path.to_string_lossy().into_owned()))
        .child(says.truncate().text_size(letters(12.5, cx)).text_color(colors(cx).muted));
    let side = |stamp| {
        div()
            .w(letters(84., cx))
            .flex_none()
            .line_height(relative(1.35))
            .text_size(letters(12.5, cx))
            .text_color(colors(cx).muted)
            .children(about(stamp, cx).into_iter().map(|word| div().truncate().child(word)))
    };
    let left = sides.map(|[left, _]| side(left).text_right().into_any_element());
    let right = sides.map(|[_, right]| side(right).into_any_element());
    let middle = div().flex_none().child(middle).into_any_element();
    [Some(picture), Some(name.into_any_element()), left, Some(middle), right].into_iter().flatten().collect()
}

/// How a file looks on one side, in a few words: its size and its date.
pub fn about(stamp: Option<Stamp>, cx: &App) -> Vec<String> {
    match stamp {
        None => vec![t("tools.compare.nothing").into()],
        Some(stamp) if stamp.kind == ItemKind::Folder => vec![t("tools.compare.folder").into()],
        Some(stamp) => {
            let changed = when(stamp.modified, SystemTime::now(), Backend::engine(cx).files.clock_offset());
            vec![size(stamp.size), changed.into()]
        }
    }
}

fn difference(difference: Difference) -> &'static str {
    match difference {
        Difference::Same => "tools.compare.is_same",
        Difference::Only(Side::Left) => "tools.compare.only_left",
        Difference::Only(Side::Right) => "tools.compare.only_right",
        Difference::Newer(Side::Left) => "tools.compare.newer_left",
        Difference::Newer(Side::Right) => "tools.compare.newer_right",
        Difference::Different => "tools.compare.different",
        Difference::Unknown => "tools.compare.unknown",
    }
}

fn sign(difference: Difference) -> &'static str {
    match difference {
        Difference::Same => "check",
        Difference::Only(Side::Left) | Difference::Newer(Side::Left) => "forward",
        Difference::Only(Side::Right) | Difference::Newer(Side::Right) => "back",
        Difference::Different => "replace",
        Difference::Unknown => "help",
    }
}

impl Focusable for CompareView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.rows.focus.clone()
    }
}

impl Render for CompareView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (view, other) = (cx.entity(), cx.entity());
        let change = move |by, _: &mut Window, cx: &mut App| {
            view.update(cx, |this, cx| {
                this.by = by;
                this.look(cx);
            });
        };
        let show = move |all, _: &mut Window, cx: &mut App| {
            other.update(cx, |this, cx| {
                this.shows_same = all;
                this.chosen.clear();
                this.show();
                cx.notify();
            });
        };
        let buttons = vec![
            pick(self.is_alone, "tools.by", self.by, worded(&BY), change, &self.run, cx),
            pick(self.is_alone, "tools.show", self.shows_same, worded(&SHOW), show, &self.run, cx),
            icon_button("tool-refresh", "refresh", t("tools.look_again"))
                .on_click(cx.listener(|this, _, _, cx| this.look(cx)))
                .into_any_element(),
        ];
        let has_list = matches!(self.state, State::Ready { .. }) && !self.shown.is_empty();
        let sum = match self.state {
            State::Ready { left_out } if !self.shown.is_empty() => Some(self.sum(left_out, cx)),
            _ => None,
        };
        let head = pane_head(self.is_alone, t("tools.compare"), Some(page::both(&self.folders).into()), buttons, cx);
        page::sheet(head, self.body(cx), sum, cx)
            .on_key_down(cx.listener(Self::key))
            // Without the list the page itself has the keyboard, so that every shortcut still works.
            .when(!has_list, |page| page.track_focus(&self.rows.focus))
    }
}
