//! The user's own scripts, in "More". Only a click starts one.

use std::rc::Rc;

use backend_core::{items::ItemPath, navigation::Place};
use backend_engine::scripts::Script;
use gpui::{Context, SharedString};

use super::{
    layer::MenuLayer,
    levels::MORE,
    rows::{Menu, Row},
    work::follow,
};
use crate::{
    app::{Backend, Command, Run},
    ui::text::t_with,
};

pub const SCRIPTS: &str = "menus.scripts";

impl MenuLayer {
    /// Adds the scripts to the open menu, when there are any. They get what the menu is for.
    pub(super) fn ask_scripts(&mut self, run: Run, cx: &mut Context<Self>) {
        self.scripts = None;
        let target = self.plain.target.as_ref().filter(|target| !target.items.is_empty() && !target.is_drop);
        let Some(items) = target.map(|target| target.items.clone()) else { return };
        // Without a thread the menu stays as it is.
        let Ok(scripts) = Backend::engine(cx).scripts.list() else { return };
        self.scripts = Some(cx.spawn(async move |layer, cx| {
            let scripts = scripts.next().await.unwrap_or_default();
            // The window may be closed by now.
            let _ = layer.update(cx, |layer, cx| {
                if scripts.is_empty() {
                    layer.missed.insert(SCRIPTS.into());
                    return;
                }
                layer.missed.remove(SCRIPTS);
                layer.plain.is_late = layer.open.as_ref().is_some_and(|open| open.shows_beside(MORE));
                layer.plain.levels.more.push(vec![Row::sub("code", SCRIPTS, menu(scripts, &items, &run))]);
                layer.refresh(cx);
            });
        }));
    }
}

fn menu(scripts: Vec<Script>, items: &[ItemPath], run: &Run) -> Menu {
    let items: Rc<[ItemPath]> = items.into();
    let row = |script: Script| {
        let (items, run) = (items.clone(), run.clone());
        if script.is_running {
            let name = SharedString::from(t_with("menus.scripts.stop", &script.name));
            let stop = Row::run("close", SCRIPTS, move |_, cx| Backend::engine(cx).scripts.stop(&script.path));
            return Row { name: Some(name), ..stop };
        }
        let name = SharedString::from(script.name);
        let start = Row::run("code", SCRIPTS, move |window, cx| {
            let job = Backend::engine(cx).scripts.run(script.path.clone(), items.to_vec());
            follow(job, run.clone(), window, cx);
        });
        Row { name: Some(name), ..start }
    };
    let run = run.clone();
    let folder =
        Row::run("folder-open", "menus.scripts.folder", move |window, cx| open_folder(run.clone(), window, cx));
    Menu::new(vec![scripts.into_iter().map(row).collect(), vec![folder]])
}

/// Shows the folder where scripts go. It is made first when there is none.
pub fn open_folder(run: Run, window: &mut gpui::Window, cx: &mut gpui::App) {
    let folder = Backend::engine(cx).scripts.folder();
    window
        .spawn(cx, async move |cx| {
            let folder = match folder {
                Ok(folder) => folder.next().await,
                Err(_) => None,
            };
            let command = match folder {
                Some(Ok(folder)) => Command::Go(Place::Folder(folder)),
                _ => Command::Tell("menus.problem.failed"),
            };
            // The window may be closed by now.
            let _ = cx.update(|window, cx| run(command, window, cx));
        })
        .detach();
}

#[cfg(test)]
#[path = "../../tests/unit/menus/scripts.rs"]
mod tests;
