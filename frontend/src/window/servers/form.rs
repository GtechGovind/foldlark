//! The form for one server: a new one, or one that is changed.

use backend_core::settings::{Server, ServerKind};
use backend_engine::remote::NewServer;
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FontWeight, IntoElement, ParentElement, PathPromptOptions, Render,
    Role, SharedString, Styled, WeakEntity, Window, div, prelude::*, px,
};
use gpui_component::{WindowExt, input::InputState};

use super::parts::{connect_after, field, line, remember, warning};
use crate::{
    app::{Arrive, Backend, is_portable},
    transfers::parts::{sheet, text},
    ui::{
        controls::{choice, icon_button, switch, text_button},
        servers::server_problem,
        text::{t, t_with},
        theme::{colors, letters},
    },
    window::MainWindow,
};

const WIDTH: f32 = 540.;
/// What the title, the buttons and the space around the form need of the window.
const AROUND: f32 = 210.;

const KINDS: [(ServerKind, &str); 4] = [
    (ServerKind::Sftp, "servers.form.kind.sftp"),
    (ServerKind::Ftp, "servers.form.kind.ftp"),
    (ServerKind::WebDav, "servers.form.kind.webdav"),
    (ServerKind::S3, "servers.form.kind.s3"),
];

struct Form {
    this: WeakEntity<MainWindow>,
    /// What the server is called now. `None` for a new one.
    before: Option<String>,
    kind: ServerKind,
    is_plain: bool,
    is_kept: bool,
    name: Entity<InputState>,
    host: Entity<InputState>,
    port: Entity<InputState>,
    user: Entity<InputState>,
    password: Entity<InputState>,
    folder: Entity<InputState>,
    key: Entity<InputState>,
    region: Entity<InputState>,
    /// Why it could not be saved like this.
    problem: Option<&'static str>,
}

/// `name` is the server to change. One that is not on the list is added with this name.
pub fn open(this: WeakEntity<MainWindow>, name: Option<&str>, window: &mut Window, cx: &mut App) {
    let known = name.and_then(|name| Backend::engine(cx).remote.server(name));
    let before = known.as_ref().map(|server| server.name.clone());
    let title =
        before.as_ref().map_or_else(|| t("servers.form.add").to_owned(), |name| t_with("servers.form.change", name));
    let server = known.unwrap_or_else(|| Server { name: name.unwrap_or_default().to_owned(), ..Server::default() });
    let form = cx.new(|cx| Form::new(this, before, server, window, cx));
    let first = form.read(cx).name.clone();
    let spoken = title.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let by_enter = form.clone();
        let head =
            text("server-title", title.clone()).pb(px(16.)).text_size(letters(20., cx)).font_weight(FontWeight(680.));
        sheet(dialog, WIDTH, 24., spoken.clone(), div().child(head).child(form.clone()), cx)
            .centered()
            .overlay_closable(false)
            .on_ok(move |_, window, cx| {
                by_enter.update(cx, |form, cx| form.save(window, cx));
                false
            })
    });
    first.update(cx, |input, cx| input.focus(window, cx));
}

/// What the secret of a server is called. A key file has a password of its own.
pub fn secret_name(kind: ServerKind, has_key: bool) -> &'static str {
    match kind {
        ServerKind::S3 => "servers.form.secret_key",
        ServerKind::Sftp if has_key => "servers.form.key_password",
        _ => "servers.form.password",
    }
}

impl Form {
    fn new(
        this: WeakEntity<MainWindow>,
        before: Option<String>,
        server: Server,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let is_kept = !is_portable(cx);
        let mut input = |value: String, example: &'static str| {
            cx.new(|cx| {
                let input = InputState::new(window, cx).default_value(value);
                if example.is_empty() { input } else { input.placeholder(t(example)) }
            })
        };
        let secret = if before.is_some() { "servers.form.password.kept" } else { "servers.form.password.later" };
        let key = server.key.map(|key| key.to_string_lossy().into_owned()).unwrap_or_default();
        let form = Self {
            this,
            before,
            kind: server.kind,
            is_plain: server.is_plain,
            is_kept,
            name: input(server.name, "servers.form.name.example"),
            host: input(server.host, "servers.form.host.example"),
            port: input(server.port.map(|port| port.to_string()).unwrap_or_default(), ""),
            user: input(server.user, ""),
            password: input(String::new(), secret),
            folder: input(server.folder, ""),
            key: input(key, "servers.form.key.example"),
            region: input(server.region, "servers.form.region.example"),
            problem: None,
        };
        form.password.update(cx, |input, cx| input.set_masked(true, window, cx));
        form.examples_follow(window, cx);
        form
    }

    /// The examples that depend on the kind of server.
    fn examples_follow(&self, window: &mut Window, cx: &mut Context<Self>) {
        let port = Server { kind: self.kind, is_plain: self.is_plain, ..Server::default() }.port().to_string();
        self.port.update(cx, |input, cx| input.set_placeholder(port, window, cx));
        let folder =
            if self.kind == ServerKind::S3 { "servers.form.bucket.example" } else { "servers.form.folder.example" };
        self.folder.update(cx, |input, cx| input.set_placeholder(t(folder), window, cx));
    }

    /// `None` when the port is no number that can be one.
    fn server(&self, cx: &App) -> Option<Server> {
        let of = |input: &Entity<InputState>| input.read(cx).value().trim().to_owned();
        let is_web = matches!(self.kind, ServerKind::WebDav | ServerKind::S3);
        let port = of(&self.port);
        let mut server = Server {
            name: of(&self.name),
            kind: self.kind,
            port: if port.is_empty() { None } else { Some(port.parse().ok().filter(|port| *port > 0)?) },
            user: of(&self.user),
            folder: of(&self.folder),
            key: Some(of(&self.key)).filter(|key| self.kind == ServerKind::Sftp && !key.is_empty()).map(Into::into),
            is_plain: self.is_plain,
            region: if self.kind == ServerKind::S3 { of(&self.region) } else { String::new() },
            ..Server::default()
        };
        take_apart(&of(&self.host), &mut server);
        server.is_plain &= is_web;
        Some(server)
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let remote = Backend::engine(cx).remote;
        let password = self.password.read(cx).value().to_string();
        let new = self.server(cx).map(|server| NewServer {
            before: self.before.clone(),
            server,
            password,
            is_kept: self.is_kept,
        });
        let problem = new.as_ref().map_or(Some("bad_address"), |new| remote.problem(new));
        // These two are about files elsewhere.
        self.problem = problem.map(|code| match code {
            "bad_name" => "server_name",
            "name_taken" => "server_name_taken",
            other => other,
        });
        cx.notify();
        if let (None, Some(new)) = (self.problem, new) {
            window.close_dialog(cx);
            let name = new.server.name.clone();
            let saving = remote.save(new);
            // The window may be closing.
            let _ = self.this.update(cx, |this, cx| connect_after(this, saving, name, Arrive::Here, window, cx));
        }
    }

    fn choose_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen =
            cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
        cx.spawn_in(window, async move |form, cx| {
            // Nothing comes when the user closes the question.
            let Ok(Ok(Some(files))) = chosen.await else { return };
            // The dialog may be closed by now.
            let _ = form.update_in(cx, |form, window, cx| {
                if let Some(file) = files.first() {
                    let file = file.to_string_lossy().into_owned();
                    form.key.update(cx, |input, cx| input.set_value(file, window, cx));
                }
            });
        })
        .detach();
    }

    fn lines(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let kind = self.kind;
        let is_s3 = kind == ServerKind::S3;
        let form = cx.weak_entity();
        let change = move |kind, window: &mut Window, cx: &mut App| {
            // The dialog may be closing.
            let _ = form.update(cx, |form, cx| {
                form.kind = kind;
                form.examples_follow(window, cx);
                cx.notify();
            });
        };
        let boxed = |name, input| line(name, field(name, input, false, cx), cx).into_any_element();
        let secret = secret_name(kind, !self.key.read(cx).value().is_empty());
        let port = div().w(px(76.)).flex().child(field("servers.form.port", &self.port, false, cx));
        let host = field("servers.form.host", &self.host, false, cx);
        let mut lines = vec![
            line("servers.form.kind", choice("servers.form.kind", kind, KINDS, change, cx), cx).into_any_element(),
            boxed("servers.form.name", &self.name),
            line("servers.form.host", div().flex_1().min_w_0().flex().gap(px(8.)).child(host).child(port), cx)
                .into_any_element(),
            boxed(if is_s3 { "servers.form.access_key" } else { "servers.form.user" }, &self.user),
            line(secret, field(secret, &self.password, true, cx), cx).into_any_element(),
        ];
        if kind == ServerKind::Sftp {
            let choose = icon_button("choose-key", "folder", t("servers.form.key.choose"))
                .on_click(cx.listener(|form, _, window, cx| form.choose_key(window, cx)));
            let key = field("servers.form.key", &self.key, false, cx);
            let both = div().flex_1().min_w_0().flex().gap(px(8.)).child(key).child(choose);
            lines.push(line("servers.form.key", both, cx).into_any_element());
        }
        lines.push(boxed(if is_s3 { "servers.form.bucket" } else { "servers.form.folder" }, &self.folder));
        if is_s3 {
            lines.push(boxed("servers.form.region", &self.region));
        }
        if matches!(kind, ServerKind::WebDav | ServerKind::S3) {
            let form = cx.weak_entity();
            let change = move |is_plain, window: &mut Window, cx: &mut App| {
                // The dialog may be closing.
                let _ = form.update(cx, |form, cx| {
                    form.is_plain = is_plain;
                    form.examples_follow(window, cx);
                    cx.notify();
                });
            };
            lines.push(
                line("servers.form.plain", switch("servers.form.plain", self.is_plain, change, cx), cx)
                    .into_any_element(),
            );
        }
        lines
    }
}

impl Render for Form {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_private = Server { kind: self.kind, is_plain: self.is_plain, ..Server::default() }.is_private();
        let open: SharedString = format!("{}. {}", t("servers.not_private"), t("servers.not_private.why")).into();
        let problem = self.problem.map(|code| {
            let words = server_problem(code).unwrap_or(code);
            text("server-problem", words).role(Role::Alert).text_color(colors(cx).danger)
        });
        let cancel = text_button("servers-no", t("servers.cancel"), false, cx)
            .debug_selector(|| "servers-no".into())
            .on_click(|_, window, cx| window.close_dialog(cx));
        let save = text_button("servers-save", t("servers.form.save"), true, cx)
            .debug_selector(|| "servers-save".into())
            .on_click(cx.listener(|form, _, window, cx| form.save(window, cx)));
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div()
                    .id("server-form")
                    // A small window scrolls, and the buttons stay in sight.
                    .max_h(window.viewport_size().height - px(AROUND))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .children(self.lines(cx))
                    .children((!is_private).then(|| warning("server-open", open, cx)))
                    .children(remember(self.is_kept, |form: &mut Self, is_kept| form.is_kept = is_kept, cx)),
            )
            .children(problem)
            .child(div().flex().justify_end().gap(px(10.)).child(cancel).child(save))
    }
}

/// People paste whole addresses, such as "https://me@files.example.com:8443/shared". What has a box of its own goes
/// there, unless the user filled it in.
fn take_apart(address: &str, server: &mut Server) {
    let mut rest = address;
    if let Some((scheme, after)) = address.split_once("://") {
        rest = after;
        server.is_plain |= scheme.eq_ignore_ascii_case("http");
    }
    if let Some((before, folder)) = rest.split_once('/') {
        rest = before;
        if server.folder.is_empty() {
            server.folder = folder.trim_end_matches('/').to_owned();
        }
    }
    if let Some((user, after)) = rest.rsplit_once('@') {
        rest = after;
        // What is behind a colon is a password, and that has no place in an address.
        if server.user.is_empty() {
            server.user = user.split(':').next().unwrap_or_default().to_owned();
        }
    }
    // An address with several colons and no brackets is all address.
    if let Some((before, port)) = rest.rsplit_once(':')
        && (!before.contains(':') || before.ends_with(']'))
        && let Ok(port) = port.parse()
    {
        rest = before;
        server.port = server.port.or(Some(port));
    }
    server.host = rest.to_owned();
}

#[cfg(test)]
#[path = "../../../tests/unit/window/servers/form.rs"]
mod tests;
