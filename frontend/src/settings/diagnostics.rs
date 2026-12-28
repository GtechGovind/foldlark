//! A look at the logs and crash reports, and saving them. The user sees every line before it is in a file.

use std::path::Path;

use backend_engine::diagnostics::Report;
use gpui::{
    AnyElement, Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Role,
    ScrollStrategy, SharedString, StatefulInteractiveElement, Styled, Task, UniformListScrollHandle, div, px,
    uniform_list,
};
use gpui_component::scroll::Scrollbar;

use super::{SettingsView, controls::button, draw::row};
use crate::{
    app::Backend,
    ui::{
        text::{number, t, t_with},
        theme::{MONO, colors, letters},
    },
    window,
};

const FILE_NAME: &str = "undofold-report.txt";
const HEIGHT: f32 = 280.;
const LINE: f32 = 20.;
/// Lines that one press of Page Down goes.
const PAGE: usize = 12;

#[derive(Default)]
pub enum Diagnosis {
    #[default]
    Closed,
    Reading {
        _work: Task<()>,
    },
    Shown {
        report: Report,
        scroll: UniformListScrollHandle,
        /// The first line on the screen, for the keyboard.
        top: usize,
        focus: FocusHandle,
    },
    Failed,
}

impl SettingsView {
    pub(super) fn diagnostics(&self, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let mut controls = div().flex().flex_wrap().items_center().justify_end().gap(px(8.));
        let words = match &self.diagnosis {
            Diagnosis::Closed => None,
            Diagnosis::Reading { .. } => Some((t("settings.diagnostics.reading").to_string(), colors(cx).muted)),
            Diagnosis::Failed => Some((t("settings.diagnostics.failed").to_string(), colors(cx).danger)),
            Diagnosis::Shown { report, .. } => Some((summary(report), colors(cx).muted)),
        };
        if let Some((words, color)) = words {
            controls = controls.child(div().text_size(letters(13., cx)).text_color(color).child(words));
        }
        if let Diagnosis::Shown { report, .. } = &self.diagnosis {
            let report = report.clone();
            let save = button(None, "settings.diagnostics.save", t("settings.diagnostics.save_all"), cx)
                .on_click(cx.listener(move |_, _, _, cx| save(report.clone(), cx)));
            let close = button(None, "settings.diagnostics.close", t("settings.diagnostics.close_it"), cx).on_click(
                cx.listener(|view, _, _, cx| {
                    view.diagnosis = Diagnosis::Closed;
                    cx.notify();
                }),
            );
            controls = controls.child(save).child(close);
        } else {
            let look = button(None, "settings.diagnostics.look", t("settings.diagnostics.look_at"), cx)
                .on_click(cx.listener(|view, _, _, cx| view.look(cx)));
            controls = controls.child(look);
        }
        div().child(row(t(label), controls)).children(self.report_lines(cx)).into_any_element()
    }

    fn report_lines(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Diagnosis::Shown { report, scroll, focus, .. } = &self.diagnosis else { return None };
        let colors = colors(cx);
        let lines = report.lines.clone();
        let list = uniform_list("report-lines", lines.len(), move |range, _, _| {
            let line = |at: usize| {
                let text = SharedString::from(&lines[at]);
                let words = div().id(at).role(Role::Paragraph).aria_label(text.clone());
                words.h(px(LINE)).whitespace_nowrap().child(text)
            };
            range.map(line).collect::<Vec<_>>()
        });
        let widest = report.lines.iter().enumerate().max_by_key(|(_, line)| line.len()).map(|(at, _)| at);
        let list = list
            .with_width_from_item(widest)
            .with_horizontal_sizing_behavior(gpui::ListHorizontalSizingBehavior::Unconstrained)
            .track_scroll(scroll)
            .size_full();
        let frame = div()
            .id("report")
            .debug_selector(|| "report".into())
            .role(Role::Document)
            .aria_label(t("settings.diagnostics"))
            .track_focus(focus)
            .tab_index(0)
            .border_1()
            .border_color(colors.line)
            .focus(|frame| frame.border_color(colors.accent_text))
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, _, cx| {
                if view.report_key(&event.keystroke.key, cx) {
                    cx.stop_propagation();
                }
            }))
            .relative()
            .h(px(HEIGHT))
            .rounded(px(12.))
            .bg(colors.background)
            .p(px(10.))
            .font_family(MONO)
            .text_size(letters(12., cx))
            .child(list)
            .child(div().absolute().inset_0().child(Scrollbar::vertical(scroll)));
        Some(frame.into_any_element())
    }

    /// Returns whether the key did something here.
    fn report_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let Diagnosis::Shown { report, scroll, top, .. } = &mut self.diagnosis else { return false };
        let last = report.lines.len().saturating_sub(1);
        *top = match key {
            "up" => top.saturating_sub(1),
            "down" => *top + 1,
            "pageup" => top.saturating_sub(PAGE),
            "pagedown" => *top + PAGE,
            "home" => 0,
            "end" => last,
            _ => return false,
        }
        .min(last);
        scroll.scroll_to_item_strict(*top, ScrollStrategy::Top);
        cx.notify();
        true
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        // One after the other.
        if matches!(self.diagnosis, Diagnosis::Reading { .. }) {
            return;
        }
        let Ok(reading) = Backend::engine(cx).diagnostics.look() else {
            self.diagnosis = Diagnosis::Failed;
            return cx.notify();
        };
        let work = cx.spawn(async move |view, cx| {
            let report = reading.next().await;
            // The page may be closed by now.
            let _ = view.update(cx, |view, cx| {
                view.diagnosis = match report {
                    Some(Ok(report)) => Diagnosis::Shown {
                        report,
                        scroll: UniformListScrollHandle::new(),
                        top: 0,
                        focus: cx.focus_handle(),
                    },
                    Some(Err(_)) | None => Diagnosis::Failed,
                };
                cx.notify();
            });
        });
        self.diagnosis = Diagnosis::Reading { _work: work };
        cx.notify();
    }
}

fn summary(report: &Report) -> String {
    let lines = t_with("settings.diagnostics.lines", number(report.lines.len()));
    match report.crashes {
        0 => lines,
        1 => format!("{}, {lines}", t("settings.diagnostics.crash")),
        crashes => format!("{}, {lines}", t_with("settings.diagnostics.crashes", number(crashes))),
    }
}

fn save(report: Report, cx: &mut Context<SettingsView>) {
    // Without a folder, Windows opens the one the user chose last.
    let chosen = cx.prompt_for_new_path(Path::new(""), Some(FILE_NAME));
    let diagnostics = Backend::engine(cx).diagnostics;
    cx.spawn(async move |_, cx| {
        // Nothing comes when the user closes the question.
        let Ok(Ok(Some(file))) = chosen.await else { return };
        let end = match diagnostics.save(report, file) {
            Ok(saving) => saving.next().await,
            Err(_) => None,
        };
        let is_saved = matches!(end, Some(Ok(())));
        let words = if is_saved { "settings.diagnostics.saved" } else { "settings.diagnostics.not_saved" };
        cx.update(|cx| window::tell(words, cx));
    })
    .detach();
}

#[cfg(test)]
#[path = "../../tests/unit/settings/diagnostics.rs"]
mod tests;
