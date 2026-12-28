//! The questions on the way to a server. Enter in a question about safety is always "no".

use backend_core::settings::Server;
use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, FontWeight, IntoElement, ParentElement, Render, Styled,
    WeakEntity, Window, div, prelude::*, px,
};
use gpui_component::{WindowExt, button::Button, dialog::DialogId, input::InputState};

use super::parts::{connect_after, field, muted, remember, warning};
use crate::{
    app::{Arrive, Backend, Command, is_portable},
    transfers::{
        confirm::{WIDTH, body},
        parts::{question, sheet, text},
    },
    ui::{
        controls::{quiet, text_button},
        servers::server_problem,
        text::{t, t_with},
        theme::{MONO, colors, letters},
    },
    window::MainWindow,
};

type This = WeakEntity<MainWindow>;

/// The server takes a while. Cancel, Escape and Enter stop it.
pub fn wait(this: This, name: &str, window: &mut Window, cx: &mut App) -> DialogId {
    let title = t_with("servers.connecting", name);
    window.open_dialog(cx, move |dialog, _, cx| {
        let (by_button, by_key, by_enter) = (this.clone(), this.clone(), this.clone());
        let stop = |this: &This, window: &mut Window, cx: &mut App| {
            // The window may be closing.
            let _ = this.update(cx, |this, cx| this.stop_connecting(window, cx));
        };
        let cancel = text_button("servers-stop", t("servers.cancel"), true, cx)
            .debug_selector(|| "servers-stop".into())
            .on_click(move |_, window, cx| stop(&by_button, window, cx));
        let why = t("servers.connecting.why").to_owned();
        let head = question("network", colors(cx).accent_text, title.clone(), why, cx);
        sheet(dialog, WIDTH, 24., title.clone(), body(head, None::<Div>, [cancel]), cx)
            .centered()
            .overlay_closable(false)
            .on_ok(move |_, window, cx| {
                stop(&by_enter, window, cx);
                false
            })
            .on_cancel(move |_, window, cx| {
                stop(&by_key, window, cx);
                false
            })
    })
}

/// The server did not let us in, or did not answer at all.
pub fn problem(this: This, name: String, then: Arrive, code: &str, window: &mut Window, cx: &mut App) {
    let words = server_problem(code).unwrap_or_else(|| t("files.error.other"));
    let again = cx.focus_handle();
    let focus = again.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let title = t_with("servers.failed", &name);
        let head = question("link-off", colors(cx).accent_text, title.clone(), words.into(), cx);
        let close = button("servers-close", "servers.close", false, cx);
        let change = Command::EditServer(Some(name.clone()));
        let change = asks(button("servers-change", "servers.change", false, cx), &this, change);
        let retry = Command::OpenServer { name: name.clone(), then: then.clone() };
        let main = button("servers-again", "servers.again", true, cx).track_focus(&again);
        let main = asks(main, &this, retry.clone());
        let by_enter = this.clone();
        sheet(dialog, WIDTH, 24., title, body(head, None::<Div>, [close, change, main]), cx).centered().on_ok(
            move |_, window, cx| {
                run_later(&by_enter, retry.clone(), window, cx);
                true
            },
        )
    });
    focus.focus(window, cx);
}

/// Whether this is the server that the user means. `shown` is what they can compare.
pub fn identity(
    this: This,
    name: String,
    then: Arrive,
    shown: String,
    is_changed: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let safe = cx.focus_handle();
    let focus = safe.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let colors = colors(cx);
        let (icon, color, title, why, yes) = if is_changed {
            let title = t_with("servers.identity.changed", &name);
            ("warning", colors.danger, title, t("servers.identity.changed.why").into(), "servers.identity.changed.yes")
        } else {
            let why = t_with("servers.identity.why", &name);
            ("shield", colors.accent_text, t("servers.identity").into(), why, "servers.identity.yes")
        };
        let key = text("servers-key", shown.clone())
            .px(px(14.))
            .py(px(10.))
            .rounded(px(11.))
            .bg(quiet(cx))
            .font_family(MONO)
            .text_size(letters(13., cx));
        let no = button("servers-no", "servers.cancel", is_changed, cx).track_focus(&safe);
        let (this, name, then, shown) = (this.clone(), name.clone(), then.clone(), shown.clone());
        let yes = text_button("servers-yes", t(yes), !is_changed, cx).debug_selector(|| "servers-yes".into()).on_click(
            move |_, window, cx| {
                window.close_dialog(cx);
                let saving = Backend::engine(cx).remote.trust(&name, shown.clone());
                // The window may be closing.
                let _ = this.update(cx, |this, cx| connect_after(this, saving, name.clone(), then.clone(), window, cx));
            },
        );
        let head = question(icon, color, title.clone(), why, cx);
        sheet(dialog, WIDTH, 24., title, body(head, Some(key), [no, yes]), cx).centered().overlay_closable(false)
    });
    focus.focus(window, cx);
}

pub fn remove(this: This, name: String, window: &mut Window, cx: &mut App) {
    let safe = cx.focus_handle();
    let focus = safe.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let title = t_with("servers.remove", &name);
        let head = question("trash", colors(cx).accent_text, title.clone(), t("servers.remove.why").into(), cx);
        let no = button("servers-no", "servers.cancel", false, cx).track_focus(&safe);
        let (this, name) = (this.clone(), name.clone());
        let yes = button("servers-yes", "servers.remove.yes", true, cx).on_click(move |_, window, cx| {
            window.close_dialog(cx);
            let removed = Backend::engine(cx).remote.remove(&name);
            // The window may be closing.
            let _ = this.update(cx, |this, cx| {
                this.tell_failures(removed, not_saved, window, cx);
                cx.notify();
            });
        });
        sheet(dialog, WIDTH, 24., title, body(head, None::<Div>, [no, yes]), cx).centered()
    });
    focus.focus(window, cx);
}

/// The key of the text for a server that could not be saved or removed as asked.
fn not_saved(code: &str) -> &'static str {
    match code {
        "password_not_forgotten" => "servers.error.password_not_forgotten",
        "password_not_saved" => "servers.error.password_not_saved",
        other => crate::window::settings_problem(other),
    }
}

/// Closes the dialog. One that also asks for something does so through [`asks`].
fn button(id: &'static str, label: &'static str, is_main: bool, cx: &App) -> Button {
    text_button(id, t(label), is_main, cx)
        .debug_selector(move || id.into())
        .on_click(|_, window, cx| window.close_dialog(cx))
}

fn asks(button: Button, this: &This, command: Command) -> Button {
    let this = this.clone();
    button.on_click(move |_, window, cx| {
        window.close_dialog(cx);
        run_later(&this, command.clone(), window, cx);
    })
}

/// After the dialog is gone, because the next one may take its place.
fn run_later(this: &This, command: Command, window: &mut Window, cx: &mut App) {
    let this = this.clone();
    window.defer(cx, move |window, cx| {
        // The window may be closing.
        let _ = this.update(cx, |this, cx| this.run(command, window, cx));
    });
}

/// Asks for the password of a server.
struct Password {
    this: This,
    server: Server,
    then: Arrive,
    was_wrong: bool,
    input: Entity<InputState>,
    is_kept: bool,
}

pub fn password(this: This, name: String, then: Arrive, was_wrong: bool, window: &mut Window, cx: &mut App) {
    let Some(server) = Backend::engine(cx).remote.server(&name) else { return };
    let title = t_with("servers.password", &name);
    let input = cx.new(|cx| InputState::new(window, cx).masked(true));
    let first = input.clone();
    let is_kept = !is_portable(cx);
    let form = cx.new(|_| Password { this, server, then, was_wrong, input, is_kept });
    window.open_dialog(cx, move |dialog, _, cx| {
        let by_enter = form.clone();
        sheet(dialog, WIDTH, 24., title.clone(), form.clone(), cx).centered().overlay_closable(false).on_ok(
            move |_, window, cx| {
                by_enter.update(cx, |form, cx| form.save(window, cx));
                false
            },
        )
    });
    first.update(cx, |input, cx| input.focus(window, cx));
}

impl Password {
    /// The name of the box, as the user knows it for this kind of server.
    fn label(&self) -> &'static str {
        super::form::secret_name(self.server.kind, self.server.key.is_some())
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let password = self.input.read(cx).value().to_string();
        if password.is_empty() {
            return self.input.update(cx, |input, cx| input.focus(window, cx));
        }
        window.close_dialog(cx);
        let name = self.server.name.clone();
        let saving = Backend::engine(cx).remote.set_password(&name, password, self.is_kept);
        // The window may be closing.
        let _ = self.this.update(cx, |this, cx| connect_after(this, saving, name, self.then.clone(), window, cx));
    }
}

impl Render for Password {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let why = if self.was_wrong { "servers.password.wrong" } else { "servers.password.why" };
        let title = t_with("servers.password", &self.server.name);
        let head = question("lock", colors(cx).accent_text, title, t(why).into(), cx);
        let label = self.label();
        let inside: AnyElement = div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(div().font_weight(FontWeight(560.)).child(t(label)))
            .child(div().flex().child(field(label, &self.input, true, cx)))
            .children((!self.server.is_private()).then(|| warning("unsafe", t("servers.password.unsafe"), cx)))
            .children(remember(self.is_kept, |form: &mut Self, is_kept| form.is_kept = is_kept, cx))
            .child(muted("server-address", self.server.host.clone(), cx))
            .into_any_element();
        let no = button("servers-no", "servers.cancel", false, cx);
        let yes = text_button("servers-yes", t("servers.sign_in"), true, cx)
            .debug_selector(|| "servers-yes".into())
            .on_click(cx.listener(|form, _, window, cx| form.save(window, cx)));
        body(head, Some(inside), [no, yes])
    }
}
