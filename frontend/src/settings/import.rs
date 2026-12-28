//! Bringing pins and options over from File Explorer.

use backend_engine::explorer_import::{Imported, import};
use gpui::{AnyElement, Context, IntoElement, ParentElement, StatefulInteractiveElement, Styled, Task, div, px};

use super::{SettingsView, controls::button, draw::row};
use crate::{
    app::{self, Backend},
    ui::{
        text::{number, t, t_with},
        theme::{colors, letters},
    },
};

/// Nothing, being read, or how it ended.
#[derive(Default)]
pub enum FromExplorer {
    #[default]
    Quiet,
    Reading {
        _work: Task<()>,
    },
    Done(Result<Imported, &'static str>),
}

impl SettingsView {
    pub(super) fn explorer_import(&self, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let colors = colors(cx);
        let (words, color) = match &self.from_explorer {
            FromExplorer::Quiet => (String::new(), colors.muted),
            FromExplorer::Reading { .. } => (t("settings.import.reading").into(), colors.muted),
            FromExplorer::Done(Ok(imported)) => (summary(imported), colors.success),
            FromExplorer::Done(Err(_)) => (t("settings.import.failed").into(), colors.danger),
        };
        let start = button(None, "settings.import.do", format!("{}, {words}", t(label)), cx)
            .on_click(cx.listener(|view, _, _, cx| view.take_from_explorer(cx)));
        let control = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap(px(12.))
            .child(div().text_size(letters(13., cx)).text_color(color).child(words))
            .child(start);
        row(t(label), control).into_any_element()
    }

    fn take_from_explorer(&mut self, cx: &mut Context<Self>) {
        // One after the other.
        if matches!(self.from_explorer, FromExplorer::Reading { .. }) {
            return;
        }
        let engine = Backend::engine(cx);
        let Ok(work) = import(&engine.home, &engine.settings) else {
            self.from_explorer = FromExplorer::Done(Err("failed"));
            return cx.notify();
        };
        let work = cx.spawn(async move |view, cx| {
            let done = work.next().await.unwrap_or(Err("failed"));
            // Also when the page is closed by now, because the settings have changed.
            cx.update(app::settings_changed);
            let _ = view.update(cx, |view, cx| {
                view.from_explorer = FromExplorer::Done(done);
                cx.notify();
            });
        });
        self.from_explorer = FromExplorer::Reading { _work: work };
        cx.notify();
    }
}

/// Such as "3 pins, 4 settings, 1 pin to a missing folder left out".
fn summary(imported: &Imported) -> String {
    let count = |many: usize, one: &'static str, more: &'static str| match many {
        0 => None,
        1 => Some(t(one).to_string()),
        _ => Some(t_with(more, number(many))),
    };
    let parts = [
        count(imported.pins, "settings.import.pin", "settings.import.pins"),
        count(imported.settings, "settings.import.setting", "settings.import.settings"),
        count(imported.gone, "settings.import.gone_one", "settings.import.gone"),
    ];
    let parts: Vec<_> = parts.into_iter().flatten().collect();
    if parts.is_empty() { t("settings.import.nothing").into() } else { parts.join(", ") }
}

#[cfg(test)]
#[path = "../../tests/unit/settings/import.rs"]
mod tests;
