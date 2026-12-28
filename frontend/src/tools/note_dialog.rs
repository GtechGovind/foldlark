//! Asks for a note about one item.

use backend_core::items::ItemPath;
use gpui::{
    App, Context, Entity, Focusable, FontWeight, KeyDownEvent, Subscription, Task, Window, div, prelude::*, px,
};
use gpui_component::{
    WindowExt,
    input::{Textarea, TextareaState},
};

use super::{list_dialog::close_on_escape, problem, problem_line};
use crate::{
    app::Backend,
    transfers::{confirm::body, parts::sheet},
    ui::{
        controls::{quiet, text_button},
        text::{t, t_with},
        theme::letters,
    },
};

const WIDTH: f32 = 520.;

struct NoteDialog {
    item: ItemPath,
    note: Entity<TextareaState>,
    problem: Option<&'static str>,
    saving: Option<Task<()>>,
    _escape: Subscription,
}

pub fn open(item: ItemPath, old: &str, window: &mut Window, cx: &mut App) {
    let old = old.to_owned();
    let dialog = cx.new(|cx| {
        let note = cx.new(|cx| TextareaState::new(window, cx).default_value(old));
        let escape = close_on_escape(note.focus_handle(cx), cx);
        NoteDialog { item, note, problem: None, saving: None, _escape: escape }
    });
    let note = dialog.read(cx).note.clone();
    window.open_dialog(cx, move |shown, _, cx| {
        sheet(shown, WIDTH, 24., t("tools.note"), dialog.clone(), cx)
            .centered()
            .overlay_closable(false)
            // Only saving closes it.
            .on_ok(|_, _, _| false)
    });
    note.update(cx, |note, cx| note.focus(window, cx));
}

impl NoteDialog {
    /// Closes only when it is saved, so that nothing typed is lost.
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving.is_some() {
            return;
        }
        let note = self.note.read(cx).value().to_string();
        let work = Backend::engine(cx).organise.save_note(self.item.clone(), note);
        self.saving = Some(cx.spawn_in(window, async move |this, cx| {
            let saved = match work {
                Ok(work) => work.next().await.unwrap_or(Err("stopped")),
                Err(_) => Err("no_thread"),
            };
            // The window may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| {
                this.saving = None;
                match saved {
                    Ok(()) => window.close_dialog(cx),
                    Err(code) => this.problem = Some(problem(code)),
                }
                cx.notify();
            });
        }));
    }
}

impl Render for NoteDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self.item.file_name().unwrap_or(self.item.as_os_str()).to_string_lossy().into_owned();
        let head = div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div()
                    .text_size(letters(18., cx))
                    .font_weight(FontWeight(680.))
                    .truncate()
                    .child(t_with("tools.note.about", name)),
            )
            .child(
                div()
                    .rounded(px(11.))
                    .bg(quiet(cx))
                    .p(px(8.))
                    .child(Textarea::new(&self.note).aria_label(t("tools.note")).appearance(false).h(px(180.))),
            )
            .children(self.problem.map(|text| problem_line(text, cx)));
        let no = text_button("tools-cancel", t("tools.cancel"), false, cx)
            .debug_selector(|| "tools-cancel".into())
            .on_click(|_, window, cx| window.close_dialog(cx));
        let yes = text_button("tools-save", t("tools.save"), true, cx)
            .debug_selector(|| "tools-save".into())
            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx)));
        // Enter starts a new line, so Ctrl Enter saves.
        div()
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "enter" && event.keystroke.modifiers.control {
                    cx.stop_propagation();
                    this.save(window, cx);
                }
            }))
            .child(body(head, None::<gpui::Div>, [no, yes]))
    }
}
