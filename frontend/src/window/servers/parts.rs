//! What the dialogs about servers have in common.

use backend_engine::Running;
use gpui::{
    App, Context, Div, Entity, FontWeight, IntoElement, ParentElement, Role, SharedString, Stateful, Styled, Window,
    div, prelude::*, px, relative,
};
use gpui_component::input::{Input, InputState};

use crate::{
    app::{Arrive, Backend, Command, is_portable},
    transfers::parts::text,
    ui::{
        controls::{quiet, switch},
        icons::icon,
        text::t,
        theme::{colors, letters},
    },
    window::{MainWindow, servers::ask},
};

/// How wide the names in front of the boxes are.
const NAMES: f32 = 130.;

/// One line of a form: its name and what can be changed.
pub fn line(name: &'static str, inside: impl IntoElement, cx: &App) -> Div {
    div()
        .min_h(px(40.))
        .flex()
        .items_center()
        .gap(px(12.))
        .child(div().w(px(NAMES)).flex_none().text_color(colors(cx).muted).child(t(name)))
        .child(div().flex_1().min_w_0().flex().items_center().gap(px(8.)).child(inside))
}

/// A box to type in.
pub fn field(name: &'static str, input: &Entity<InputState>, is_secret: bool, cx: &App) -> Div {
    div()
        .debug_selector(|| name.into())
        .flex_1()
        .min_w_0()
        .h(px(38.))
        .px(px(12.))
        .flex()
        .items_center()
        .rounded(px(11.))
        .bg(quiet(cx))
        .child(
            Input::new(input).aria_label(t(name)).appearance(false).px_0().when(is_secret, |input| input.mask_toggle()),
        )
}

/// Whether Windows keeps the password longer than until the user signs out. An app that runs from a folder and a
/// private window do not ask, because nothing of them may stay.
pub fn remember<T: 'static>(is_on: bool, change: fn(&mut T, bool), cx: &Context<T>) -> Option<Div> {
    if is_portable(cx) || Backend::engine(cx).is_private {
        return None;
    }
    let this = cx.weak_entity();
    let switch = switch(
        "servers.form.remember",
        is_on,
        move |is_on, _, cx| {
            // The dialog may be closing.
            let _ = this.update(cx, |this, cx| {
                change(this, is_on);
                cx.notify();
            });
        },
        cx,
    );
    let why = muted("remember-why", t("servers.form.remember.why"), cx);
    let about = div().flex_1().min_w_0().child(div().font_weight(FontWeight(560.)).child(t("servers.form.remember")));
    Some(div().flex().items_center().gap(px(16.)).child(about.child(why)).child(switch))
}

pub fn muted(id: &'static str, words: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    text(id, words).text_size(letters(12.5, cx)).line_height(relative(1.4)).text_color(colors(cx).muted)
}

/// A line with a sign that nobody misses.
pub fn warning(id: &'static str, words: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let words = words.into();
    div()
        .id(id)
        .role(Role::Alert)
        .aria_label(words.clone())
        .flex()
        .gap(px(10.))
        .line_height(relative(1.4))
        .child(icon("warning", px(18.)).text_color(colors(cx).accent_text))
        .child(div().flex_1().min_w_0().child(words))
}

/// Waits until everything is saved, tells what was not, and signs in.
pub fn connect_after(
    this: &mut MainWindow,
    saving: std::io::Result<Running<&'static str>>,
    name: String,
    then: Arrive,
    window: &mut Window,
    cx: &mut Context<MainWindow>,
) {
    let Ok(saving) = saving else { return this.tell("window.busy", window, cx) };
    this.connecting.job = Some(cx.spawn_in(window, async move |this, cx| {
        let mut problem = None;
        while let Some(code) = saving.next().await {
            problem = problem.or(Some(code));
        }
        // The window may be closed by now.
        let _ = this.update_in(cx, |this, window, cx| match problem {
            Some(code) => ask::problem(cx.weak_entity(), name, then, code, window, cx),
            None => this.run(Command::OpenServer { name, then }, window, cx),
        });
    }));
}
