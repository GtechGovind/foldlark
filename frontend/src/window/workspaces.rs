//! Named sets of tabs: the window shows one of them, or none. Ctrl K switches between them.

use std::{io, rc::Rc};

use backend_core::{
    actions::ActionId,
    logs::{Job, events},
    navigation::{SavedWindow, Tab, Tabs},
};
use backend_engine::Running;
use gpui::{
    AnyElement, App, ClickEvent, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, WeakEntity, Window, div, px,
};

use super::{
    MainWindow, opening, session,
    sidebar::groups::{Asked, Named, ask_name},
};
use crate::{
    app::Backend,
    menus,
    ui::{
        controls::pressable,
        icons::icon,
        text::t_with,
        theme::{colors, sizes},
    },
};

const ASKED: Asked = Asked { icon: "tab", title: "window.workspace.name", button: "window.workspace.save" };

impl MainWindow {
    /// Saves, renames or removes a workspace. False when it is none of these.
    pub(super) fn workspace_action(&mut self, id: ActionId, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match id {
            ActionId::SaveWorkspace => {
                let this = cx.weak_entity();
                let named: Named = Rc::new(move |name, window, cx| {
                    // The window may be closing.
                    let _ = this.update(cx, |this, cx| this.save_workspace(name, window, cx));
                });
                window.defer(cx, move |window, cx| ask_name(&ASKED, String::new(), window, cx, named));
            }
            ActionId::RenameWorkspace => {
                let Some(old) = self.workspace.clone() else { return true };
                let (this, shown) = (cx.weak_entity(), old.clone());
                let named: Named = Rc::new(move |name, window, cx| rename(&this, &old, name, window, cx));
                window.defer(cx, move |window, cx| ask_name(&ASKED, shown, window, cx, named));
            }
            ActionId::RemoveWorkspace => {
                let Some(name) = self.workspace.clone() else { return true };
                let removed = Backend::engine(cx).workspaces.remove(&name);
                // The tabs stay open. Only the name and the way back to them are gone.
                self.after(removed, window, cx, move |this, (), _, cx| this.name_workspace(None, cx));
            }
            _ => return false,
        }
        true
    }

    /// Everything that is open here becomes a workspace, and this window shows it from now on.
    fn save_workspace(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let saved = SavedWindow { workspace: Some(name.clone()), ..self.saved(cx) };
        let added = Backend::engine(cx).workspaces.add(saved);
        self.after(added, window, cx, move |this, (), _, cx| this.name_workspace(Some(name), cx));
    }

    fn name_workspace(&mut self, name: Option<String>, cx: &mut Context<Self>) {
        self.workspace = name;
        session::changed(cx);
        cx.notify();
    }

    /// Shows a workspace in this window in place of its tabs, or goes to the window that has it already.
    pub(super) fn open_workspace(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.workspace.as_deref() == Some(name.as_str()) {
            return;
        }
        let own = cx.entity_id();
        let is_there = |view: &WeakEntity<Self>| {
            view.entity_id() != own
                && view.read_with(cx, |view, _| view.workspace.as_deref() == Some(name.as_str())).unwrap_or(false)
        };
        if let Some((other, _)) = opening::windows(cx).into_iter().find(|(_, view)| is_there(view)) {
            // It was there a moment ago.
            return cx.defer(move |cx| _ = other.update(cx, |_, window, _| window.activate_window()));
        }
        let job = Job::start(events::WORKSPACE_OPEN);
        let engine = Backend::engine(cx);
        // Written before the other one is read.
        engine.workspaces.keep(&[self.saved(cx)]);
        let Ok(opened) = engine.workspaces.open(&name) else {
            job.failed("no_thread");
            return self.tell("window.busy", window, cx);
        };
        cx.spawn_in(window, async move |this, cx| {
            let answer = opened.next().await.unwrap_or(Err("failed"));
            // The window may be closing.
            let _ = this.update_in(cx, |this, window, cx| match answer {
                Ok(saved) => this.show_workspace(saved, job, window, cx),
                Err(code) => {
                    job.failed(code);
                    this.tell(problem(code), window, cx);
                }
            });
        })
        .detach();
    }

    /// Only the tab in front is read now, the others when they are chosen.
    fn show_workspace(&mut self, saved: SavedWindow, job: Job, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tabs) = Tabs::restore(saved.tabs, saved.active) else { return job.failed("damaged") };
        if self.workspace.is_none() {
            // Without a name, Ctrl Shift T is the way back to them.
            session::add_closed_tabs(self.saved(cx), cx);
        }
        self.tabs = tabs;
        self.panes.clear();
        self.unchecked = self.tabs.all().iter().map(Tab::id).collect();
        self.workspace = saved.workspace;
        self.end_going(cx);
        self.show_tab(window, cx);
        self.focus_pane(window, cx);
        job.done(Some(self.tabs.all().len() as u64));
    }

    /// Does `then` with the answer, or tells why there is none.
    fn after<T: Send + 'static>(
        &mut self,
        job: io::Result<Running<Result<T, &'static str>>>,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let Ok(job) = job else { return self.tell("window.busy", window, cx) };
        cx.spawn_in(window, async move |this, cx| {
            let answer = job.next().await.unwrap_or(Err("failed"));
            // The window may be closing.
            let _ = this.update_in(cx, |this, window, cx| match answer {
                Ok(answer) => then(this, answer, window, cx),
                Err(code) => this.tell(problem(code), window, cx),
            });
        })
        .detach();
    }

    /// The name of the workspace in the title bar. It opens a menu.
    pub(super) fn workspace_name(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let name = self.workspace.clone()?;
        let muted = colors(cx).muted;
        let button = pressable("workspace", t_with("window.workspace.shown", &name), cx)
            .debug_selector(|| "workspace".into())
            .h(px(30.))
            .flex_none()
            .max_w(px(160.))
            .ml(px(4.))
            .px(px(10.))
            .gap(px(6.))
            .rounded(px(10.))
            .text_size(px(sizes(cx).text - 1.))
            .text_color(muted)
            .child(div().min_w_0().truncate().child(name))
            .child(icon("chevron-down", px(14.)).text_color(muted))
            .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                let menu = menus::workspace_menu(&this.situation(false, cx));
                menus::open(menu, event.position(), this.run.clone(), window, cx);
            }));
        Some(button.into_any_element())
    }
}

fn rename(this: &WeakEntity<MainWindow>, old: &str, name: String, window: &mut Window, cx: &mut App) {
    // The window may be closing.
    let _ = this.update(cx, |this, cx| {
        let renamed = Backend::engine(cx).workspaces.rename(old, &name);
        this.after(renamed, window, cx, move |this, (), _, cx| this.name_workspace(Some(name), cx));
    });
}

/// Why a workspace was not opened or saved.
pub(super) fn problem(code: &str) -> &'static str {
    match code {
        "name_taken" => "window.workspace.name_taken",
        "not_there" => "window.workspace.not_there",
        "damaged" => "window.workspace.damaged",
        "too_many" => "window.workspace.too_many",
        "disk_full" => "window.workspace.disk_full",
        "access_denied" => "window.workspace.access_denied",
        _ => "window.workspace.failed",
    }
}

#[cfg(test)]
#[path = "../../tests/unit/window/workspaces.rs"]
mod tests;
