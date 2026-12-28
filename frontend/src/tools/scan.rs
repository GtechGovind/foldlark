//! Lets the antivirus look at files, and shows what it says.

use backend_core::items::ItemPath;
use backend_engine::security::Scan;
use gpui::{App, AppContext, Context, Div, Entity, FontWeight, Role, SharedString, Task, Window, div, prelude::*, px};
use gpui_component::{WindowExt, dialog::DialogId, scroll::ScrollableElement};

use crate::{
    app::{Backend, Command, Run},
    transfers::{self, sheet},
    ui::{
        controls::text_button,
        icons::icon,
        text::{t, t_with},
        theme::{colors, letters},
    },
};

const WIDTH: f32 = 520.;
const MOST_HEIGHT: f32 = 260.;
/// Where Windows removes what was found.
const REMOVE: &str = "ms-settings:windowsdefender";

pub struct ScanWindow {
    items: Vec<ItemPath>,
    run: Run,
    dangerous: Vec<ItemPath>,
    /// Could not be looked at, with the reason.
    unknown: Vec<(ItemPath, &'static str)>,
    state: State,
    dialog: Option<DialogId>,
    /// Dropping it stops the scan.
    _reader: Task<()>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Checking,
    Done,
    Failed(&'static str),
}

/// Starts to check `items`, and shows it in `window`.
pub fn show(items: Vec<ItemPath>, run: Run, window: &mut Window, cx: &mut App) -> Entity<ScanWindow> {
    let view = cx.new(|cx| ScanWindow::new(items, run, cx));
    view.update(cx, |view, cx| view.open(window, cx));
    view
}

impl ScanWindow {
    fn new(items: Vec<ItemPath>, run: Run, cx: &mut Context<Self>) -> Self {
        let job = Backend::engine(cx).security.scan(items.clone());
        let reader = cx.spawn(async move |this, cx| {
            let mut hear = |event| {
                this.update(cx, |this: &mut Self, cx| {
                    this.hear(event);
                    cx.notify();
                })
                .is_ok()
            };
            let Ok(job) = job else {
                hear(Scan::Failed("failed"));
                return;
            };
            while let Some(event) = job.next().await {
                if !hear(event) {
                    return;
                }
            }
        });
        let state = State::Checking;
        Self { items, run, dangerous: Vec::new(), unknown: Vec::new(), state, dialog: None, _reader: reader }
    }

    fn hear(&mut self, event: Scan) {
        match event {
            Scan::Dangerous(item) => self.dangerous.push(item),
            Scan::Unknown(item, code) => self.unknown.push((item, code)),
            Scan::Done => self.state = State::Done,
            Scan::Failed(code) => self.state = State::Failed(code),
        }
    }

    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (this, owner) = (cx.weak_entity(), cx.entity());
        // The dialog keeps this view alive. Closing it drops the view, which stops the scan.
        self.dialog = Some(window.open_dialog(cx, move |dialog, _, cx| {
            let _ = &owner;
            // The window may be closing.
            let Ok(inside) = this.update(cx, |this, cx| this.draw(cx)) else { return dialog };
            sheet(dialog, WIDTH, 26., t("scan.title"), inside, cx).overlay_closable(false)
        }));
    }

    /// An icon, whether it is a warning, and what to say.
    fn result(&self) -> (&'static str, bool, SharedString) {
        match self.state {
            State::Failed("no_antivirus") => ("warning", true, t("scan.no_antivirus").into()),
            State::Failed(_) => ("warning", true, t("scan.failed").into()),
            _ if !self.dangerous.is_empty() => ("warning", true, t("scan.dangerous").into()),
            State::Checking => ("shield", false, t("scan.checking").into()),
            // Nothing is known about any of them, so nothing good may be said.
            State::Done if !self.unknown.is_empty() => ("warning", true, t("scan.not_all").into()),
            State::Done => ("check", false, t("scan.clean").into()),
        }
    }

    fn draw(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let (sign, is_warning, text) = self.result();
        let what = match self.items.as_slice() {
            [one] => transfers::name(one),
            many => t_with("transfers.items", many.len()),
        };
        let dangerous = self.dangerous.iter().map(|item| (transfers::name(item), None));
        let unknown = self.unknown.iter().map(|(item, code)| (transfers::name(item), Some(transfers::error(code))));
        let lines: Vec<_> = dangerous.chain(unknown).enumerate().map(|(at, line)| found(at, line, cx)).collect();
        let is_checking = self.state == State::Checking;
        let remove = (!self.dangerous.is_empty()).then(|| {
            let run = self.run.clone();
            text_button("scan-remove", t("scan.remove"), true, cx)
                .debug_selector(|| "scan-remove".into())
                .on_click(move |_, window, cx| run(Command::OpenSettingsPage(REMOVE), window, cx))
        });
        div()
            .id("scan")
            .debug_selector(|| "scan".into())
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(div().text_size(letters(18., cx)).font_weight(FontWeight(680.)).child(t("scan.title")))
            .child(div().truncate().text_color(colors.muted).child(what))
            .child(
                div()
                    .id("scan-result")
                    .role(if is_warning { Role::Alert } else { Role::Status })
                    .aria_label(text.clone())
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(icon(sign, px(22.)).text_color(if is_warning { colors.danger } else { colors.accent_text }))
                    .child(div().flex_1().min_w_0().child(text)),
            )
            .when(!lines.is_empty(), |all| {
                all.child(div().max_h(px(MOST_HEIGHT)).overflow_y_scrollbar().children(lines))
            })
            .child(
                div().flex().justify_end().gap(px(10.)).children(remove).child(
                    text_button("scan-close", t(if is_checking { "scan.stop" } else { "scan.close" }), false, cx)
                        .debug_selector(|| "scan-close".into())
                        .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
                ),
            )
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dialog) = self.dialog.take() {
            window.close_dialog_by_id(dialog, cx);
        }
    }
}

/// One item, with the reason when it could not be looked at.
fn found(at: usize, (name, reason): (String, Option<&'static str>), cx: &App) -> gpui::Stateful<Div> {
    let label = reason.map_or_else(|| name.clone(), |reason| format!("{name}. {reason}"));
    let reason = reason.map(|reason| div().text_color(colors(cx).muted).child(reason));
    div()
        .id(at)
        .role(Role::Label)
        .aria_label(label)
        .py(px(6.))
        .child(div().truncate().font_weight(FontWeight(560.)).child(name))
        .children(reason)
}

#[cfg(test)]
#[path = "../../tests/unit/tools/scan.rs"]
mod tests;
