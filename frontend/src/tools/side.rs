//! Two files side by side: the lines of two texts, or two pictures.

use std::{ops::Range, sync::Arc};

use backend_core::{items::ItemPath, preview::Beside};
use backend_engine::{compare::Texts, media::is_picture};
use gpui::{
    AnyElement, App, Context, FocusHandle, Focusable, IntoElement, KeyDownEvent, ObjectFit, Render, RenderImage, Task,
    Window, div, img, prelude::*, px,
};

use super::{
    page::{self, foot, message, pane_head, reason},
    rows::Rows,
};
use crate::{
    app::Backend,
    preview::to_image,
    ui::{
        controls::{component_icon, icon_button, text_button},
        text::{number, t, t_with},
        theme::{MONO, colors},
    },
};

/// Larger pictures are made smaller: two of them share the window.
const EDGE: u32 = 1600;

enum State {
    Reading,
    Texts(Arc<Texts>),
    Pictures([Option<Arc<RenderImage>>; 2]),
    Failed(&'static str),
}

pub struct SideView {
    /// Without a split view. The pane says it when it draws the page.
    pub(super) is_alone: bool,
    files: [ItemPath; 2],
    state: State,
    /// The first line of each place that differs.
    places: Vec<usize>,
    rows: Rows,
    /// Dropping it stops the work.
    _work: Task<()>,
}

impl SideView {
    pub fn new(files: [ItemPath; 2], cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            is_alone: true,
            files,
            state: State::Reading,
            places: Vec::new(),
            rows: Rows::new(cx),
            _work: Task::ready(()),
        };
        this.look(cx);
        this
    }

    pub fn look(&mut self, cx: &mut Context<Self>) {
        self.state = State::Reading;
        cx.notify();
        let engine = Backend::engine(cx);
        let [left, right] = self.files.clone();
        if is_picture(&left) && is_picture(&right) {
            let both = [left, right].map(|file| engine.media.picture(file, EDGE));
            self._work = cx.spawn(async move |this, cx| {
                let mut pictures = [None, None];
                for (at, picture) in both.into_iter().enumerate() {
                    let picture = match picture {
                        Ok(picture) => picture.next().await.unwrap_or(Err("stopped")),
                        Err(_) => Err("no_thread"),
                    };
                    // One broken picture says so on its own side.
                    pictures[at] = picture.ok().and_then(to_image);
                }
                // The view may be gone by now.
                let _ = this.update(cx, |this, cx| {
                    this.state = State::Pictures(pictures);
                    cx.notify();
                });
            });
            return;
        }
        let texts = engine.compare.texts(left, right);
        self._work = cx.spawn(async move |this, cx| {
            let texts = match texts {
                Ok(texts) => texts.next().await.unwrap_or(Err("stopped")),
                Err(_) => Err("no_thread"),
            };
            let _ = this.update(cx, |this, cx| {
                match texts {
                    Ok(texts) => {
                        this.places = differences(&texts.rows);
                        this.rows.settle(texts.rows.len(), |_| true);
                        this.state = State::Texts(Arc::new(texts));
                    }
                    Err(code) => this.state = State::Failed(code),
                }
                cx.notify();
            });
        });
    }

    /// To the next place that differs, or to the one before.
    fn go(&mut self, forward: bool, cx: &mut Context<Self>) {
        let now = self.rows.at;
        let next = if forward {
            self.places.iter().find(|place| **place > now)
        } else {
            self.places.iter().rev().find(|place| **place < now)
        };
        // From the last one on to the first.
        let next = next.or(if forward { self.places.first() } else { self.places.last() });
        if let Some(next) = next {
            self.rows.go(*next);
            cx.notify();
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let State::Texts(texts) = &self.state else { return };
        if !self.rows.focus.is_focused(window) {
            return;
        }
        let keys = event.keystroke.modifiers;
        match event.keystroke.key.as_str() {
            "n" if !keys.modified() => self.go(true, cx),
            "p" if !keys.modified() => self.go(false, cx),
            _ if self.rows.key(event, texts.rows.len(), |_| true) => cx.notify(),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn draw_lines(&mut self, lines: Range<usize>, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let State::Texts(texts) = &self.state else { return Vec::new() };
        lines.filter_map(|at| Some(self.line(at, texts, *texts.rows.get(at)?, window, cx))).collect()
    }

    fn line(&self, at: usize, texts: &Texts, row: Beside, window: &Window, cx: &App) -> AnyElement {
        let colors = colors(cx);
        let half = |lines: &[String], line: Option<usize>| {
            let text = line.and_then(|line| lines.get(line)).cloned().unwrap_or_default();
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(8.))
                .when(!row.is_same && line.is_some(), |half| half.bg(colors.selected))
                .when(line.is_none(), |half| half.bg(colors.background))
                .child(
                    div()
                        .w(px(44.))
                        .flex_none()
                        .text_right()
                        .text_color(colors.muted)
                        .children(line.map(|line| number(line + 1))),
                )
                .child(div().min_w_0().truncate().child(text))
        };
        let text = |lines: &[String], line: Option<usize>| {
            line.and_then(|line| lines.get(line)).cloned().unwrap_or_else(|| t("tools.compare.nothing").into())
        };
        let says = if row.is_same {
            text(&texts.left, row.left)
        } else {
            let both = t_with("tools.side.differs", text(&texts.left, row.left));
            both.replacen("{}", &text(&texts.right, row.right), 1)
        };
        self.rows
            .thin_line(at, says, window, cx)
            .font_family(MONO)
            .child(half(&texts.left, row.left))
            .child(half(&texts.right, row.right))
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
            State::Reading => message("file", t("tools.side.reading"), Vec::new(), cx).into_any_element(),
            State::Failed(code) => message("link-off", t(reason(code)), vec![again()], cx).into_any_element(),
            State::Texts(texts) if texts.rows.is_empty() => {
                message("file", t("tools.side.empty"), Vec::new(), cx).into_any_element()
            }
            State::Texts(texts) => {
                let list = self.rows.list(t("tools.side"), texts.rows.len(), Self::draw_lines, cx);
                list.px(page::beside_lines(self.is_alone)).into_any_element()
            }
            State::Pictures(pictures) => {
                let half = |at: usize, picture: &Option<Arc<RenderImage>>| {
                    let name = page::file_name(&self.files[at]);
                    div()
                        .id(("tool-picture", at))
                        .role(gpui::Role::Image)
                        .aria_label(name)
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(match picture {
                            Some(picture) => {
                                img(picture.clone()).size_full().object_fit(ObjectFit::ScaleDown).into_any_element()
                            }
                            None => message("image", t("tools.problem.no_picture"), Vec::new(), cx).into_any_element(),
                        })
                };
                let halves = pictures.iter().enumerate().map(|(at, picture)| half(at, picture)).collect::<Vec<_>>();
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap(px(12.))
                    .px(page::side(self.is_alone))
                    .children(halves)
                    .into_any_element()
            }
        }
    }

    fn sum(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let State::Texts(texts) = &self.state else { return None };
        if self.places.is_empty() {
            return (!texts.rows.is_empty())
                .then(|| foot(self.is_alone, t("tools.side.same"), Vec::new()).into_any_element());
        }
        let says = t_with("tools.compare.differences", number(self.places.len()));
        let before = text_button("tool-before", t("tools.side.before"), false, cx)
            .icon(component_icon("up"))
            .on_click(cx.listener(|this, _, _, cx| this.go(false, cx)));
        let next = text_button("tool-next", t("tools.side.next"), false, cx)
            .icon(component_icon("down"))
            .debug_selector(|| "tool-next".into())
            .on_click(cx.listener(|this, _, _, cx| this.go(true, cx)));
        Some(foot(self.is_alone, says, vec![before, next]).into_any_element())
    }
}

/// Where lines that differ begin. Lines in a row are one place.
fn differences(rows: &[Beside]) -> Vec<usize> {
    let starts = |at: usize| !rows[at].is_same && (at == 0 || rows[at - 1].is_same);
    (0..rows.len()).filter(|at| starts(*at)).collect()
}

impl Focusable for SideView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.rows.focus.clone()
    }
}

impl Render for SideView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let refresh = icon_button("tool-refresh", "refresh", t("tools.look_again"))
            .on_click(cx.listener(|this, _, _, cx| this.look(cx)))
            .into_any_element();
        let has_list = matches!(&self.state, State::Texts(texts) if !texts.rows.is_empty());
        div()
            .size_full()
            .flex()
            .flex_col()
            .text_color(colors(cx).text)
            .on_key_down(cx.listener(Self::key))
            // Without the list the page itself has the keyboard, so that every shortcut still works.
            .when(!has_list, |page| page.track_focus(&self.rows.focus))
            .child(pane_head(self.is_alone, t("tools.side"), Some(page::both(&self.files).into()), vec![refresh], cx))
            .child(self.body(cx))
            .children(self.sum(cx))
    }
}
