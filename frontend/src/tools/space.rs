//! Where the space went: a map of a drive, what can be cleaned up, and folders with nothing in them.

use std::{cell::Cell, collections::HashSet, path::Path, rc::Rc};

use backend_core::{
    items::ItemPath,
    navigation::{Place, Tool},
};
use backend_engine::{
    drives::{Drive, DriveState},
    space::Space,
};
use gpui::{
    AnyElement, App, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels, Render, SharedString,
    Size, StatefulInteractiveElement, Styled, Task, Window, div, prelude::FluentBuilder, px,
};

use super::{
    page::{INSIDE, arrows, message, note, page, pick, to_settings, waiting, worded},
    space_lists::Line,
};
use crate::{
    app::{Backend, Command, Run},
    ui::{
        controls::{icon_button, pressable},
        icons::icon,
        text::{number, size, t, t_with},
        theme::colors,
        touch,
    },
    window::words::{drive_name, has_tools},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Show {
    Map,
    CleanUp,
    Empty,
}

const SHOWS: [(Show, &str); 3] =
    [(Show::Map, "tools.space.map"), (Show::CleanUp, "tools.space.clean"), (Show::Empty, "tools.space.empty")];

/// The map or the list never gets lower. In a low pane the page scrolls.
pub(super) const LEAST: f32 = 190.;

pub struct SpaceView {
    pub(super) run: Run,
    /// Without a split view. The pane says it when it draws the page.
    pub(super) is_alone: bool,
    pub(super) show: Show,
    drives: Vec<Drive>,
    /// How large the map was drawn.
    pub(super) map_size: Rc<Cell<Size<Pixels>>>,
    /// What the map shows. `None` until there is a drive.
    pub(super) at: Option<ItemPath>,
    pub(super) map: Option<Result<Space, &'static str>>,
    pub(super) lines: Vec<Line>,
    pub(super) list_state: ListState,
    pub(super) ticked: HashSet<ItemPath>,
    _drives: Task<()>,
    /// Dropping it ends the work.
    pub(super) reading: Task<()>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ListState {
    Reading,
    Failed(&'static str),
    Done { has_more: bool },
}

impl SpaceView {
    /// `letter` is the drive to begin with. Without it that is the one Windows runs from.
    pub fn new(letter: Option<char>, run: Run, cx: &mut Context<Self>) -> Self {
        let drives = match Backend::engine(cx).drives.watch() {
            Ok(drives) => cx.spawn(async move |view, cx| {
                while let Some(drives) = drives.next().await {
                    if view.update(cx, |view, cx| view.show_drives(drives, letter, cx)).is_err() {
                        return;
                    }
                }
            }),
            // The engine logs it, and the page keeps its placeholders.
            Err(_) => Task::ready(()),
        };
        Self {
            run,
            is_alone: true,
            show: Show::Map,
            drives: Vec::new(),
            map_size: Rc::default(),
            at: None,
            map: None,
            lines: Vec::new(),
            list_state: ListState::Reading,
            ticked: HashSet::new(),
            _drives: drives,
            reading: Task::ready(()),
        }
    }

    pub(super) fn show_drives(&mut self, drives: Vec<Drive>, letter: Option<char>, cx: &mut Context<Self>) {
        self.drives = drives;
        self.drives.retain(|drive| has_tools(drive.kind) && matches!(drive.state, DriveState::Ready(_)));
        let is_here = |at: &ItemPath| self.drives.iter().any(|drive| at.starts_with(&drive.root));
        if !self.at.as_ref().is_some_and(is_here) {
            let own = letter.map_or_else(|| std::env::var("SystemDrive").unwrap_or_default(), String::from);
            let is_own = |drive: &&Drive| drive.root.to_string_lossy().starts_with(&own);
            let first = self
                .drives
                .iter()
                .find(is_own)
                .or(self.drives.first().filter(|_| letter.is_none() || self.at.is_some()));
            self.at = first.map(|drive| drive.root.clone());
            self.look(cx);
        }
        cx.notify();
    }

    pub(super) fn go_into(&mut self, folder: ItemPath, cx: &mut Context<Self>) {
        self.at = Some(folder);
        self.look(cx);
    }

    fn choose(&mut self, show: Show, cx: &mut Context<Self>) {
        self.show = show;
        self.look(cx);
    }

    /// Files were deleted, so a list may name what is gone. The map hears of it by itself.
    pub fn work_ended(&mut self, cx: &mut Context<Self>) {
        if self.show != Show::Map {
            self.look(cx);
        }
    }

    /// Asks for what is to be shown now, and drops what was asked before.
    pub(super) fn look(&mut self, cx: &mut Context<Self>) {
        self.reading = Task::ready(());
        match self.show {
            Show::Map => self.read_map(cx),
            Show::CleanUp => self.read_leftovers(cx),
            Show::Empty => self.read_empty(cx),
        }
        cx.notify();
    }

    fn read_map(&mut self, cx: &mut Context<Self>) {
        self.map = None;
        let Some(at) = self.at.clone() else { return };
        let Ok(running) = Backend::engine(cx).search.space(at) else {
            self.map = Some(Err("failed"));
            return;
        };
        self.reading = cx.spawn(async move |view, cx| {
            while let Some(space) = running.next().await {
                let shown = view.update(cx, |view, cx| {
                    view.map = Some(space);
                    cx.notify();
                });
                if shown.is_err() {
                    return;
                }
            }
        });
    }

    pub(super) fn send(&self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        let run = self.run.clone();
        // The window reads this page while it runs a command, so it must not be busy with this click.
        window.defer(cx, move |window, cx| run(command, window, cx));
    }

    /// The drives, and the way up and out of the map.
    fn places(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let drives: Vec<AnyElement> = self
            .drives
            .iter()
            .enumerate()
            .map(|(at, drive)| {
                let (name, root) = (drive_name(drive), drive.root.clone());
                let is_shown = self.at.as_ref().is_some_and(|at| at.starts_with(&root));
                pressable(("space-drive", at), name.clone(), cx)
                    .debug_selector(|| format!("space-drive-{at}"))
                    .aria_selected(is_shown)
                    .h(px(touch::target(32.)))
                    .px(px(12.))
                    .gap(px(8.))
                    .rounded(px(9.))
                    .cursor_pointer()
                    .when(is_shown, |drive| drive.bg(colors.selected))
                    .hover(move |drive| drive.bg(colors.raised))
                    .child(icon("drive", px(16.)))
                    .child(name)
                    .on_click(cx.listener(move |view, _, _, cx| view.go_into(root.clone(), cx)))
                    .into_any_element()
            })
            .collect();
        div().flex_none().flex().flex_wrap().items_center().gap(px(4.)).px(px(INSIDE)).children(drives)
    }

    fn way(&self, line: String, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let at = self.at.clone()?;
        let up = at.parent().map(Path::to_path_buf).filter(|_| self.show == Show::Map);
        let up = up.map(|up| {
            icon_button("space-up", "up", t("tools.space.up"))
                .debug_selector(|| "space-up".into())
                .on_click(cx.listener(move |view, _, _, cx| view.go_into(up.clone(), cx)))
        });
        let open = at.clone();
        let open = icon_button("space-open", "folder-open", t("tools.space.open")).on_click(
            cx.listener(move |view, _, window, cx| view.send(Command::Go(Place::Folder(open.clone())), window, cx)),
        );
        let path = SharedString::from(at.display().to_string());
        Some(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(6.))
                .pr(px(INSIDE))
                .children(up)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .child(div().pl(px(INSIDE)).min_w_0().truncate().font_weight(FontWeight(600.)).child(path))
                        .child(note(line, cx).flex_initial().min_w_0().truncate()),
                )
                .child(open),
        )
    }

    /// Why there is nothing, with the way to the switch that helps.
    pub(super) fn failed(&self, code: &str, cx: &App) -> AnyElement {
        let help = (code == "index_is_off").then(|| to_settings(&self.run, cx));
        message("storage", failure(code), help.into_iter().collect(), cx).into_any_element()
    }

    fn map_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let body = match &self.map {
            None => return waiting("tools.space.adding", cx),
            Some(Err(code)) => return self.failed(code, cx),
            Some(Ok(space)) => space,
        };
        let total = body.total;
        let line = t(if total.is_partial { "tools.space.partial" } else { "tools.space.total" });
        let line = line.replacen("{size}", &size(total.bytes), 1);
        let line = line.replacen("{files}", &number(total.files as usize), 1);
        div()
            .flex_1()
            .min_h(px(LEAST))
            .flex()
            .flex_col()
            .children(self.way(line, cx))
            .child(self.map(body, cx))
            .into_any_element()
    }
}

/// Why there is nothing to show.
fn failure(code: &str) -> &'static str {
    t(match code {
        "index_is_off" => "tools.space.off",
        "not_in_index" => "tools.space.not_read",
        _ => "tools.failed",
    })
}

impl Render for SpaceView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.weak_entity();
        let choose = move |show, _: &mut Window, cx: &mut App| {
            // The page may be closed by now.
            let _ = view.update(cx, |view, cx| view.choose(show, cx));
        };
        let shows = pick(self.is_alone, "tools.space.show", self.show, worded(&SHOWS), choose, &self.run, cx);
        let page = arrows(page(&Tool::Space(None), self.is_alone, vec![shows], cx));
        match self.show {
            Show::Map => page.child(self.places(cx)).child(self.map_page(cx)),
            Show::Empty => page.child(self.places(cx)).child(self.list_page(cx)),
            Show::CleanUp => page.child(self.list_page(cx)),
        }
    }
}

/// Such as "12 items, 4.5 GB".
pub(super) fn sum(count: usize, bytes: u64) -> String {
    [t_with("tools.space.ticked", number(count)), size(bytes)].join(", ")
}

#[cfg(test)]
#[path = "../../tests/unit/tools/space.rs"]
mod tests;
