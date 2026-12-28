//! Asks for the password of an archive.

use std::path::Path;

use backend_engine::{archives::Password, operations::Reply};
use gpui::{App, AppContext, WeakEntity, Window, div, prelude::*, px};
use gpui_component::{
    WindowExt,
    dialog::DialogId,
    input::{Input, InputEvent, InputState},
};

use super::{
    Transfers,
    confirm::{WIDTH, body},
    parts::{question, sheet},
    words::name,
};
use crate::ui::{
    controls::{quiet, text_button},
    text::{t, t_with},
    theme::colors,
};

/// Without an answer the archive stays closed. An empty password is no answer.
pub fn open(
    view: WeakEntity<Transfers>,
    id: usize,
    archive: &Path,
    wrong: bool,
    window: &mut Window,
    cx: &mut App,
) -> DialogId {
    let title = t_with("transfers.ask.password", name(archive));
    let input = cx.new(|cx| InputState::new(window, cx).masked(true));
    let give = {
        let (view, input) = (view.clone(), input.clone());
        move |window: &mut Window, cx: &mut App| {
            let password = input.read(cx).value().to_string();
            if !password.is_empty() {
                // The window may be closing.
                let _ = view.update(cx, |view, cx| view.answer(id, Reply::Password(Password(password)), window, cx));
            }
        }
    };
    let on_enter = give.clone();
    let enter = window.subscribe(&input, cx, move |_, event: &InputEvent, window, cx| {
        if matches!(event, InputEvent::PressEnter { .. }) {
            on_enter(window, cx);
        }
    });
    let focused = input.clone();
    let dialog = window.open_dialog(cx, move |dialog, _, cx| {
        // Lives as long as the dialog.
        let _ = &enter;
        let colors = colors(cx);
        let refuse = {
            let view = view.clone();
            move |window: &mut Window, cx: &mut App| {
                // The window may be closing.
                let _ = view.update(cx, |view, cx| view.answer(id, Reply::No, window, cx));
            }
        };
        let (on_no, on_yes) = (refuse.clone(), give.clone());
        let no = text_button("transfers-no", t("transfers.cancel"), false, cx)
            .debug_selector(|| "transfers-no".into())
            .on_click(move |_, window, cx| on_no(window, cx));
        let yes = text_button("transfers-yes", t("transfers.ask.password.yes"), true, cx)
            .debug_selector(|| "transfers-yes".into())
            .on_click(move |_, window, cx| on_yes(window, cx));
        let (color, why) = if wrong {
            (colors.danger, "transfers.ask.password.wrong")
        } else {
            (colors.accent_text, "transfers.ask.password.why")
        };
        let head = question("lock", color, title.clone(), t(why).into(), cx);
        let field = div()
            .rounded(px(11.))
            .bg(quiet(cx))
            .child(Input::new(&input).mask_toggle().aria_label(t("transfers.password")).appearance(false).h(px(40.)));
        sheet(dialog, WIDTH, 24., title.clone(), body(head, Some(field), [no, yes]), cx)
            .centered()
            .overlay_closable(false)
            .on_ok(|_, _, _| false)
            .on_cancel(move |_, window, cx| {
                refuse(window, cx);
                false
            })
    });
    focused.update(cx, |input, cx| input.focus(window, cx));
    dialog
}
