//! Which program "Open in editor" starts.

use backend_engine::shell::Editor;
use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, Task,
    Window, div,
};

use super::{SettingsView, draw::row};
use crate::{
    app::Backend,
    menus::{self, Choice, Menu, Row},
    ui::{controls::drop_button, text::t, theme::colors},
};

/// The editors on this PC. `None` while we look.
#[derive(Default)]
pub struct Editors {
    found: Option<Vec<Editor>>,
    looking: Option<Task<()>>,
}

impl SettingsView {
    pub(super) fn find_editors(&mut self, cx: &mut Context<Self>) {
        let Ok(looking) = Backend::engine(cx).shell.editors() else { return };
        self.editors.looking = Some(cx.spawn(async move |view, cx| {
            let found = looking.next().await;
            // The page may be closed by now.
            let _ = view.update(cx, |view, cx| {
                view.editors = Editors { found, looking: None };
                cx.notify();
            });
        }));
    }

    pub(super) fn editor(&self, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let editors = self.editors.found.as_deref().unwrap_or_default();
        // The one that opens, also when the file names an editor that is not on this PC.
        let now = editors.iter().find(|editor| editor.id == self.now.editor).or(editors.first());
        let Some(now) = now.copied() else {
            let words = if self.editors.found.is_some() { "settings.editor.none" } else { "settings.editor.looking" };
            return row(t(label), div().text_color(colors(cx).muted).child(t(words))).into_any_element();
        };
        let (choose, at) = drop_button(label, now.name, cx);
        let choose = choose.on_click(cx.listener(move |view, _, window, cx| {
            let editors = view.editors.found.iter().flatten();
            let row = |editor: &Editor| {
                let (id, page) = (editor.id, cx.weak_entity());
                let work = move |_: &mut Window, cx: &mut App| {
                    let _ = page.update(cx, |view, cx| view.change(move |new| new.editor = id.into(), cx));
                };
                let name = Some(SharedString::from(editor.name));
                Row { icon: None, name, ..Row::new("", label, Choice::Do(std::rc::Rc::new(work))) }
                    .checked(id == now.id)
            };
            let menu = Menu::new(vec![editors.map(row).collect()]);
            menus::open(menu, at.get(), view.run.clone(), window, cx);
        }));
        row(t(label), choose).into_any_element()
    }
}
