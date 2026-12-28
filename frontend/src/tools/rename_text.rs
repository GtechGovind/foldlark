//! The names of a batch rename as text, one in each line.

use gpui::{AppContext, Context, Entity, IntoElement, ParentElement, Styled, Subscription, Window, div, px};
use gpui_component::input::{InputEvent, Textarea, TextareaState};

use super::BatchRename;
use crate::ui::{controls::quiet, text::t};

pub(super) struct NamesText {
    pub input: Entity<TextareaState>,
    _events: Subscription,
}

impl BatchRename {
    /// Goes on with the names that the steps made. The steps come back when the text is closed.
    pub(super) fn edit_as_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let old = |at: usize| self.list.items()[at].path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let new = |at: usize| self.names.lines.get(at).and_then(|line| line.name.clone());
        let names: Vec<_> = (0..self.list.items().len()).map(|at| new(at).unwrap_or_else(|| old(at))).collect();
        let input = cx.new(|cx| TextareaState::new(window, cx).default_value(names.join("\n")));
        let events = cx.subscribe(&input, |page, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                page.look_again(cx);
            }
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.text = Some(NamesText { input, _events: events });
        self.saving = None;
        self.look_again(cx);
    }

    pub(super) fn leave_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.text = None;
        self.focus(window, cx);
        self.look_again(cx);
    }

    pub(super) fn text_view(&self, text: &NamesText, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let input = Textarea::new(&text.input).aria_label(t("tools.rename.as_text")).appearance(false).h_full();
        div().flex_1().min_w_0().min_h(px(120.)).p(px(6.)).rounded(px(14.)).bg(quiet(cx)).child(input)
    }
}
