//! The page "Add-ons": what other people wrote for the app, and the user's own scripts.

use std::{cell::RefCell, io, path::PathBuf, rc::Rc};

use backend_core::settings::{Extension, Manifest, Trouble, Want};
use backend_engine::{Running, extensions::Offer};
use gpui::{
    AnyElement, App, Context, Div, IntoElement, ParentElement, PathPromptOptions, Stateful, StatefulInteractiveElement,
    Styled, Window, div, prelude::*, px,
};
use gpui_component::{WindowExt, button::Button};

use super::{
    SettingsView,
    controls::{button, switch},
    draw::row,
    options::{Control::Part, Group, Page, Part as Own, Setting},
};
use crate::{
    app::{self, Backend, Command},
    menus,
    transfers::{
        self,
        confirm::{WIDTH, body},
        parts::{question, sheet, text},
    },
    ui::{
        controls::text_button,
        icons::icon,
        text::{t, t_with},
        theme::{colors, letters},
    },
};

type Work = io::Result<Running<Result<(), &'static str>>>;
type Install = Rc<dyn Fn(&mut Window, &mut App)>;

pub const PAGE: Page = Page {
    title: "settings.extensions",
    icon: "shapes",
    columns: [
        &[Group {
            title: "settings.extensions.installed",
            rows: &[Setting { label: "settings.extensions.install", control: Part(Own::Extensions) }],
        }],
        &[Group {
            title: "settings.scripts",
            rows: &[Setting { label: "settings.scripts.folder", control: Part(Own::Scripts) }],
        }],
    ],
};

impl SettingsView {
    pub(super) fn extensions(&self, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let rows: Vec<_> = self.now.extensions.iter().map(|extension| one(extension, cx)).collect();
        let choose = button(Some("plus"), "settings.extensions.choose", t(label), cx)
            .on_click(cx.listener(|view, _, window, cx| view.choose_extension(window, cx)));
        div().children(rows).child(row(t(label), choose)).into_any_element()
    }

    pub(super) fn scripts(&self, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let open = button(Some("folder-open"), "settings.scripts.open", t("settings.scripts.open"), cx)
            .on_click(cx.listener(|view, _, window, cx| menus::open_scripts_folder(view.run.clone(), window, cx)));
        row(t(label), open).into_any_element()
    }

    fn choose_extension(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: true, directories: false, multiple: false, prompt: None };
        let chosen = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |view, cx| {
            // Nothing comes when the user closes the question.
            let Ok(Ok(Some(files))) = chosen.await else { return };
            let Some(file) = files.into_iter().next() else { return };
            // The page may be closed by now.
            let _ = view.update_in(cx, |view, window, cx| view.check_extension(file, window, cx));
        })
        .detach();
    }

    /// Checks a zip file, and asks before anything of it can run.
    pub(super) fn check_extension(&mut self, zip: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let checking = Backend::engine(cx).extensions.look_into(zip);
        self.extension_work = Some(cx.spawn_in(window, async move |view, cx| {
            let offer = match checking {
                Ok(checking) => checking.next().await.unwrap_or(Err("failed")),
                Err(_) => Err("failed"),
            };
            // The page may be closed by now.
            let _ = view.update_in(cx, |view, window, cx| match offer {
                Ok(offer) if offer.must_ask() => {
                    let (manifest, wants, is_update) = (offer.manifest.clone(), offer.new_wants(), offer.old.is_some());
                    // Closing the question drops the offer, and with it what was unpacked.
                    let (offer, view) = (RefCell::new(Some(offer)), cx.weak_entity());
                    let yes = move |window: &mut Window, cx: &mut App| {
                        let Some(offer) = offer.borrow_mut().take() else { return };
                        // The page may be closed by now. Then nothing is installed.
                        let _ = view.update(cx, |view, cx| view.install(offer, window, cx));
                    };
                    ask(&manifest, wants, is_update, Rc::new(yes), window, cx);
                }
                Ok(offer) => view.install(offer, window, cx),
                Err(code) => problem(code, window, cx),
            });
        }));
    }

    fn install(&mut self, offer: Offer, window: &mut Window, cx: &mut Context<Self>) {
        let work = Backend::engine(cx).extensions.install(offer);
        self.finish(work, "settings.extensions.done", window, cx);
    }

    fn remove_extension(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let work = Backend::engine(cx).extensions.remove(id);
        self.finish(work, "settings.extensions.removed", window, cx);
    }

    fn finish(&mut self, work: Work, done: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let run = self.run.clone();
        // Not kept, because it goes on when the page is closed, and the menus must hear of it.
        cx.spawn_in(window, async move |_, cx| {
            let result = match work {
                Ok(work) => work.next().await.unwrap_or(Err("failed")),
                Err(_) => Err("failed"),
            };
            // The window may be closed by now.
            let _ = cx.update(|window, cx| {
                app::follow_changes(cx);
                match result {
                    Ok(()) => run(Command::Tell(done), window, cx),
                    Err(code) => problem(code, window, cx),
                }
            });
        })
        .detach();
    }
}

/// An add-on with what it may do, a switch, and a button to remove it.
fn one(extension: &Extension, cx: &mut Context<SettingsView>) -> impl IntoElement + use<> {
    let manifest = &extension.manifest;
    let state = match extension.trouble {
        _ if manifest.check().is_err() => t("settings.extensions.unreadable").into(),
        Some(Trouble::Slow) => t("settings.extensions.slow").into(),
        Some(Trouble::Crashed) => t("settings.extensions.crashed").into(),
        None => {
            let wants: Vec<_> = manifest.new_wants(None).into_iter().map(may).collect();
            if wants.is_empty() { t("settings.extensions.wants.nothing").into() } else { wants.join(" · ") }
        }
    };
    let (id, view) = (manifest.id.clone(), cx.weak_entity());
    let change = move |is_on, _: &mut Window, cx: &mut App| {
        let id = id.clone();
        // The page may be closed by now.
        let _ = view.update(cx, |view, cx| view.change(move |settings| settings.use_extension(&id, is_on), cx));
    };
    let id = manifest.id.clone();
    let spoken = t_with("settings.extensions.remove_what", &manifest.name);
    let remove = button(None, "settings.extensions.remove", spoken, cx)
        .on_click(cx.listener(move |view, _, window, cx| view.remove_extension(id.clone(), window, cx)));
    let use_it = switch(t_with("settings.extensions.use", &manifest.name), !extension.is_off, change, cx);
    let about = div().child(format!("{} {}", manifest.name, manifest.version)).child(muted(
        gpui::SharedString::from(format!("state-{}", manifest.id)),
        state,
        cx,
    ));
    row(about, div().flex().items_center().gap(px(14.)).child(remove).child(use_it))
}

fn may(want: Want) -> &'static str {
    t(match want {
        Want::Names => "settings.extensions.wants.names",
        Want::Read => "settings.extensions.wants.read",
        Want::Write => "settings.extensions.wants.write",
    })
}

fn muted(id: impl Into<gpui::ElementId>, words: String, cx: &App) -> Stateful<Div> {
    text(id, words)
        .pt(px(2.))
        .text_size(letters(13., cx))
        .font_weight(gpui::FontWeight(450.))
        .text_color(colors(cx).muted)
}

/// Says what an add-on wants, and installs it only after a yes. The safe button has the focus.
pub(super) fn ask(
    manifest: &Manifest,
    wants: Vec<Want>,
    is_update: bool,
    install: Install,
    window: &mut Window,
    cx: &mut App,
) {
    let (title, why) = if is_update {
        ("settings.extensions.more", "settings.extensions.more.why")
    } else {
        ("settings.extensions.ask", "settings.extensions.ask.why")
    };
    let title = t_with(title, &manifest.name);
    // Two add-ons can have one name, but never one id.
    let which = format!("{} {} · {}", manifest.name, manifest.version, manifest.id);
    let wants: Vec<_> = wants.into_iter().map(may).collect();
    let wants = if wants.is_empty() { vec![t("settings.extensions.wants.nothing")] } else { wants };
    let safe = cx.focus_handle();
    let focus = safe.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let colors = colors(cx);
        let line = |(at, want): (usize, &&'static str)| {
            let sign = icon("chevron-right", px(16.)).text_color(colors.muted);
            div().flex().items_center().gap(px(8.)).child(sign).child(text(("extension-want", at), *want))
        };
        let list = div().flex().flex_col().gap(px(8.)).children(wants.iter().enumerate().map(line)).child(muted(
            "extension-which",
            which.clone(),
            cx,
        ));
        let no = closes("extension-no", "settings.extensions.no", cx).track_focus(&safe);
        let install = install.clone();
        let yes = text_button("extension-yes", t("settings.extensions.yes"), true, cx)
            .debug_selector(|| "extension-yes".into())
            .on_click(move |_, window, cx| {
                window.close_dialog(cx);
                install(window, cx);
            });
        let head = question("shapes", colors.accent_text, title.clone(), t(why).into(), cx);
        sheet(dialog, WIDTH, 24., title.clone(), body(head, Some(list), [no, yes]), cx)
            .centered()
            .overlay_closable(false)
    });
    focus.focus(window, cx);
}

fn problem(code: &str, window: &mut Window, cx: &mut App) {
    let words = match code {
        "addon_none" => t("settings.extensions.problem.none"),
        "addon_unreadable" => t("settings.extensions.problem.unreadable"),
        "addon_too_new" => t("settings.extensions.problem.too_new"),
        "addon_unsafe" => t("settings.extensions.problem.unsafe"),
        "addon_too_large" => t("settings.extensions.problem.too_large"),
        "addon_no_program" => t("settings.extensions.problem.no_program"),
        other => transfers::error(other),
    };
    let focus = cx.focus_handle();
    let button = focus.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let title = t("settings.extensions.problem");
        let head = question("warning", colors(cx).danger, title.into(), words.into(), cx);
        let close = closes("extension-close", "menus.add_on.close", cx).track_focus(&button);
        sheet(dialog, WIDTH, 24., title, body(head, None::<gpui::Div>, [close]), cx).centered()
    });
    focus.focus(window, cx);
}

fn closes(id: &'static str, label: &'static str, cx: &App) -> Button {
    text_button(id, t(label), false, cx)
        .debug_selector(move || id.into())
        .on_click(|_, window, cx| window.close_dialog(cx))
}
