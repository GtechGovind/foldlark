//! Lists the older copies of a file or folder that Windows kept. Each can be looked at, and brought back next to
//! what is there now.

use backend_core::{
    items::{ItemKind, ItemPath},
    navigation::Place,
    operations::names::version_name,
};
use backend_engine::versions::Version;
use gpui::{App, AppContext, Context, Div, Entity, FontWeight, Role, Stateful, Task, Window, div, prelude::*, px};
use gpui_component::{WindowExt, dialog::DialogId, scroll::ScrollableElement};

use crate::{
    app::{Backend, Command, FileWork, Run},
    files::words::{moment, moment_in_names},
    transfers::{self, sheet},
    ui::{
        controls::text_button,
        icons::icon,
        text::{size, t, t_with},
        theme::{colors, letters},
    },
};

const WIDTH: f32 = 600.;
const MOST_HEIGHT: f32 = 360.;

pub struct VersionsWindow {
    item: ItemPath,
    run: Run,
    /// `None` while Windows is asked.
    found: Option<Result<Vec<Version>, &'static str>>,
    clock_offset: i64,
    dialog: Option<DialogId>,
    /// Dropping it stops the search.
    reader: Task<()>,
}

/// Looks for older copies of `item`, and shows them in `window`.
pub fn show(item: ItemPath, run: Run, window: &mut Window, cx: &mut App) -> Entity<VersionsWindow> {
    let view = cx.new(|cx| VersionsWindow::new(item, run, cx));
    view.update(cx, |view, cx| view.open(window, cx));
    view
}

impl VersionsWindow {
    fn new(item: ItemPath, run: Run, cx: &mut Context<Self>) -> Self {
        let engine = Backend::engine(cx);
        let job = engine.versions.list(item.clone());
        let reader = cx.spawn(async move |this, cx| {
            let found = match job {
                Ok(job) => job.next().await.unwrap_or(Err("failed")),
                Err(_) => Err("failed"),
            };
            // The dialog may be closed by now.
            let _ = this.update(cx, |this, cx| {
                this.found = Some(found);
                cx.notify();
            });
        });
        Self { item, run, found: None, clock_offset: engine.files.clock_offset(), dialog: None, reader }
    }

    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (this, owner) = (cx.weak_entity(), cx.entity());
        // The dialog keeps this view alive. Closing it drops the view, which stops the search.
        self.dialog = Some(window.open_dialog(cx, move |dialog, _, cx| {
            let _ = &owner;
            // The window may be closing.
            let Ok(inside) = this.update(cx, |this, cx| this.draw(cx)) else { return dialog };
            sheet(dialog, WIDTH, 26., t("versions.title"), inside, cx)
        }));
    }

    fn draw(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let said = |sign, text: &'static str, is_problem: bool| {
            let color = if is_problem { colors(cx).danger } else { colors(cx).muted };
            div()
                .id("versions-state")
                .role(if is_problem { Role::Alert } else { Role::Status })
                .aria_label(text)
                .flex()
                .items_center()
                .gap(px(12.))
                .child(icon(sign, px(22.)).text_color(color))
                .child(div().flex_1().min_w_0().child(text))
                .into_any_element()
        };
        let list = match &self.found {
            None => said("clock", t("versions.searching"), false),
            Some(Err(code)) => said("warning", transfers::error(code), true),
            Some(Ok(all)) if all.is_empty() => said("history", t("versions.none"), false),
            Some(Ok(all)) => div()
                .id("versions-list")
                .role(Role::List)
                .aria_label(t("versions.title"))
                .max_h(px(MOST_HEIGHT))
                .overflow_y_scrollbar()
                .children(all.iter().enumerate().map(|(at, version)| self.line(at, version, cx)))
                .into_any_element(),
        };
        div()
            .id("versions")
            .debug_selector(|| "versions".into())
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(div().text_size(letters(18., cx)).font_weight(FontWeight(680.)).child(t("versions.title")))
            .child(div().truncate().text_color(colors(cx).muted).child(transfers::name(&self.item)))
            .child(list)
            .child(
                div().flex().justify_end().child(
                    text_button("versions-close", t("versions.close"), false, cx)
                        .debug_selector(|| "versions-close".into())
                        .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
                ),
            )
    }

    fn line(&self, at: usize, version: &Version, cx: &mut Context<Self>) -> Stateful<Div> {
        // The date of the file says more than the date of the backup, which comes only when it has none.
        let when = moment(version.modified.unwrap_or(version.kept), self.clock_offset);
        let size = (!version.is_folder).then(|| size(version.size));
        let label = size.iter().fold(when.clone(), |label, size| format!("{label}, {size}"));
        let button =
            |name: &'static str, text: &'static str, act: fn(&mut Self, usize, &mut Window, &mut Context<Self>)| {
                text_button((name, at), t(text), false, cx)
                    .tooltip(t_with("versions.of", &when).replacen("{}", t(text), 1))
                    .debug_selector(move || format!("{name}-{at}"))
                    .on_click(cx.listener(move |this, _, window, cx| act(this, at, window, cx)))
            };
        div()
            .id(("version", at))
            .role(Role::ListItem)
            .aria_label(label)
            .flex()
            .items_center()
            .gap(px(10.))
            .py(px(6.))
            .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight(560.)).child(when.clone()))
            .children(size.map(|size| div().flex_none().text_color(colors(cx).muted).child(size)))
            .child(button("version-look", "versions.look", Self::look))
            .child(button("version-restore", "versions.restore", Self::restore))
    }

    fn version(&self, at: usize) -> Option<Version> {
        self.found.as_ref()?.as_ref().ok()?.get(at).cloned()
    }

    /// Folders open in a tab, where everything can be copied from. Files show in the preview.
    fn look(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(version) = self.version(at) else { return };
        self.close(window, cx);
        let command = if version.is_folder {
            Command::GoInNewTab(Place::Folder(version.path))
        } else {
            Command::Preview(version.path)
        };
        (self.run.clone())(command, window, cx);
    }

    /// The current one stays as it is. The copy gets the date of the old one in its name.
    fn restore(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(version) = self.version(at) else { return };
        self.close(window, cx);
        let when = moment_in_names(version.modified.unwrap_or(version.kept), self.clock_offset);
        let kind = if version.is_folder { ItemKind::Folder } else { ItemKind::File };
        let to = self.item.with_file_name(version_name(&transfers::name(&self.item), kind, &when));
        let work = FileWork::RestoreVersion { version: version.path, to };
        (self.run.clone())(Command::Work(work), window, cx);
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reader = Task::ready(());
        if let Some(dialog) = self.dialog.take() {
            window.close_dialog_by_id(dialog, cx);
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/tools/versions.rs"]
mod tests;
