//! Asks for the name of a tag, a collection or a saved search, and for the colour and shape of a tag.

use backend_core::{
    items::ItemPath,
    organise::{COLORS, List, ListId, ListKind, SHAPES, TagLook, check_name},
};
use gpui::{App, Context, Entity, Focusable, FontWeight, Role, Subscription, Task, Window, div, prelude::*, px};
use gpui_component::{
    WindowExt,
    input::{Input, InputEvent, InputState},
};

use super::{
    now, problem, problem_line,
    tags::{COLOR_NAMES, SHAPE_NAMES, sign},
};
use crate::{
    app::Backend,
    transfers::{
        confirm::{WIDTH, body},
        parts::sheet,
    },
    ui::{
        controls::{pressable, quiet, text_button},
        text::t,
        theme::{colors, letters},
    },
};

struct ListDialog {
    list: List,
    /// They go into the list when it is saved.
    items: Vec<ItemPath>,
    name: Entity<InputState>,
    /// Why the name cannot be used, or was not saved.
    problem: Option<&'static str>,
    saving: Option<Task<()>>,
    _events: [Subscription; 2],
}

pub fn open(list: List, items: Vec<ItemPath>, window: &mut Window, cx: &mut App) {
    let title = t(title(&list));
    let dialog = cx.new(|cx| ListDialog::new(list, items, window, cx));
    let name = dialog.read(cx).name.clone();
    window.open_dialog(cx, move |shown, _, cx| {
        sheet(shown, WIDTH, 24., title, dialog.clone(), cx)
            .centered()
            .overlay_closable(false)
            // Saving closes it. Enter alone must not: the name may be taken.
            .on_ok(|_, _, _| false)
    });
    name.update(cx, |name, cx| {
        name.focus(window, cx);
        name.select_all(window, cx);
    });
}

fn title(list: &List) -> &'static str {
    match (list.id == ListId::NEW, list.kind) {
        (true, ListKind::Tag) => "tools.new.tag",
        (true, ListKind::Collection) => "tools.new.collection",
        (true, ListKind::Search) => "tools.new.search",
        (false, ListKind::Tag) => "tools.change.tag",
        (false, ListKind::Collection) => "tools.change.collection",
        (false, ListKind::Search) => "tools.change.search",
    }
}

impl ListDialog {
    fn new(list: List, items: Vec<ItemPath>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).default_value(list.name.clone()));
        let typed = cx.subscribe_in(&name, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::Change => {
                // An empty box is plain to see. It is said only when the user wants to save it.
                let checked = this.checked_name(cx);
                this.problem = checked.err().filter(|code| *code != "empty_name").map(problem);
                cx.notify();
            }
            InputEvent::PressEnter { .. } => this.save(window, cx),
            InputEvent::Focus | InputEvent::Blur => {}
        });
        let escape = close_on_escape(name.focus_handle(cx), cx);
        Self { list, items, name, problem: None, saving: None, _events: [typed, escape] }
    }

    fn checked_name(&self, cx: &App) -> Result<String, &'static str> {
        let List { id, kind, .. } = self.list;
        check_name(&self.name.read(cx).value(), kind, Some(id), &now(cx).lists).map_err(|problem| problem.code())
    }

    /// Closes only when it is saved, so that nothing typed is lost.
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving.is_some() {
            return;
        }
        let name = match self.checked_name(cx) {
            Ok(name) => name,
            Err(code) => {
                self.problem = Some(problem(code));
                return cx.notify();
            }
        };
        let list = List { name, ..self.list.clone() };
        let work = Backend::engine(cx).organise.save_list(list, self.items.clone());
        self.saving = Some(cx.spawn_in(window, async move |this, cx| {
            let saved = match work {
                Ok(work) => work.next().await.unwrap_or(Err("stopped")),
                Err(_) => Err("no_thread"),
            };
            // The window may be closed by now.
            let _ = this.update_in(cx, |this, window, cx| {
                this.saving = None;
                match saved {
                    Ok(_) => window.close_dialog(cx),
                    Err(code) => this.problem = Some(problem(code)),
                }
                cx.notify();
            });
        }));
    }

    fn change_look(&mut self, look: TagLook, cx: &mut Context<Self>) {
        self.list.look = look;
        cx.notify();
    }

    /// All colours or all shapes in a row, with the one in use marked.
    fn looks(
        &self,
        name: &'static str,
        looks: Vec<(TagLook, &'static str)>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let selected = colors(cx).selected;
        let looks: Vec<_> = looks
            .into_iter()
            .enumerate()
            .map(|(at, (look, label))| {
                let is_on = look == self.list.look;
                pressable((name, at), t(label), cx)
                    .debug_selector(move || format!("{name}-{at}"))
                    .role(Role::RadioButton)
                    .aria_toggled(is_on.into())
                    .size(px(36.))
                    .justify_center()
                    .rounded(px(10.))
                    .cursor_pointer()
                    .when(is_on, |button| button.bg(selected))
                    .child(sign(&List { look, ..self.list.clone() }, 20., cx))
                    .on_click(cx.listener(move |this, _, _, cx| this.change_look(look, cx)))
            })
            .collect();
        div().id(name).role(Role::RadioGroup).aria_label(t(name)).flex().flex_wrap().gap(px(4.)).children(looks)
    }
}

/// A text box would keep Escape for itself.
pub fn close_on_escape<T: 'static>(text_box: gpui::FocusHandle, cx: &mut Context<T>) -> Subscription {
    cx.intercept_keystrokes(move |event, window, cx| {
        if event.keystroke.key == "escape" && text_box.is_focused(window) {
            cx.stop_propagation();
            window.close_dialog(cx);
        }
    })
}

impl Render for ListDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = self.list.look;
        let looks = (self.list.kind == ListKind::Tag).then(|| {
            let of_color =
                (0..COLORS).zip(COLOR_NAMES).map(move |(color, name)| (TagLook { color, ..look }, name)).collect();
            let of_shape =
                (0..SHAPES).zip(SHAPE_NAMES).map(move |(shape, name)| (TagLook { shape, ..look }, name)).collect();
            div().flex().flex_col().gap(px(6.)).child(self.looks("tools.color", of_color, cx)).child(self.looks(
                "tools.shape",
                of_shape,
                cx,
            ))
        });
        let head = div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(div().text_size(letters(18., cx)).font_weight(FontWeight(680.)).child(t(title(&self.list))))
            .child(
                div()
                    .rounded(px(11.))
                    .bg(quiet(cx))
                    .px(px(12.))
                    .child(Input::new(&self.name).aria_label(t("tools.name")).appearance(false).px_0().h(px(40.))),
            )
            .children(self.problem.map(|text| problem_line(text, cx)));
        let no = text_button("tools-cancel", t("tools.cancel"), false, cx)
            .debug_selector(|| "tools-cancel".into())
            .on_click(|_, window, cx| window.close_dialog(cx));
        let yes = text_button("tools-save", t("tools.save"), true, cx)
            .debug_selector(|| "tools-save".into())
            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx)));
        body(head, looks, [no, yes])
    }
}
