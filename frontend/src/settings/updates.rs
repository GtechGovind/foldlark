//! The version of the app and what there is to do about a newer one, on the page "Windows".

use backend_engine::updates::{Update, UpdateState};
use gpui::{
    AnyElement, App, ClickEvent, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use super::{
    SettingsView,
    controls::{button, switch},
    draw::row,
};
use crate::{
    app::{
        Backend,
        updates::{self, UpdateStep},
    },
    ui::{
        motion,
        text::{size, t, t_with},
        theme::{colors, letters},
    },
};

impl SettingsView {
    /// The version, and behind it how far an update is.
    pub(super) fn version(&self, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let version = t_with(label, env!("CARGO_PKG_VERSION"));
        if !Backend::engine(cx).updates.are_possible() {
            return row(version, div()).into_any_element();
        }
        row(version, update(&updates::step(cx), cx)).into_any_element()
    }
}

impl SettingsView {
    /// The switch for one look a day.
    pub(super) fn daily_look(&self, label: &'static str, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !Backend::engine(cx).updates.are_possible() {
            return None;
        }
        let view = cx.weak_entity();
        let change = move |is_on: bool, _: &mut Window, cx: &mut App| {
            // The page may be closed by now.
            let _ = view.update(cx, |view, cx| view.change(move |settings| settings.look_for_updates = is_on, cx));
        };
        Some(row(t(label), switch(t(label), self.now.look_for_updates, change, cx)).into_any_element())
    }
}

/// What is known, and the buttons that help now.
fn update(step: &UpdateStep, cx: &App) -> AnyElement {
    let (words, is_wrong) = words(step);
    let colors = colors(cx);
    let ring = matches!(step, UpdateStep::Looking | UpdateStep::Waiting(_)).then(|| motion::spinner(18., cx));
    let said = (!words.is_empty()).then(|| {
        div()
            .id("update-said")
            .debug_selector(|| "update-said".into())
            .role(if is_wrong { Role::Alert } else { Role::Status })
            .aria_label(SharedString::from(words.clone()))
            .text_size(letters(13., cx))
            .text_color(if is_wrong { colors.danger } else { colors.muted })
            .child(words)
    });
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_end()
        .gap(px(10.))
        .children(ring)
        .children(said)
        .children(buttons(step).into_iter().map(|(label, press)| {
            button(None, label, t(label), cx).on_click(move |_: &ClickEvent, _: &mut Window, cx| press.run(cx))
        }))
        .into_any_element()
}

/// The text beside the buttons, and whether something is wrong.
fn words(step: &UpdateStep) -> (String, bool) {
    let text = match step {
        UpdateStep::Quiet => String::new(),
        UpdateStep::Looking => t("updates.looking").into(),
        UpdateStep::Newest => t("updates.newest").into(),
        UpdateStep::Known(update) => t_with("updates.known", &update.version),
        UpdateStep::Fetching(update, done) => {
            t_with("updates.fetching", size(*done)).replacen("{}", &size(update.bytes), 1)
        }
        UpdateStep::Waiting(_) => t("updates.waiting").into(),
        UpdateStep::Failed(code, _) => return (t(trouble(code)).into(), true),
    };
    (text, false)
}

/// What to say about a reason. Those that nobody can do anything about are one.
fn trouble(code: &str) -> &'static str {
    match code {
        "offline" => "updates.trouble.offline",
        "no_release" => "updates.trouble.no_release",
        "not_signed" | "too_big" | "not_secure" => "updates.trouble.not_ours",
        "cut_off" => "updates.trouble.cut_off",
        "disk_full" => "updates.trouble.disk_full",
        "plugin_missing" => "updates.trouble.missing",
        _ => "updates.trouble.other",
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Press {
    Look,
    Fetch(Update),
    Install(Update),
    Page(String),
    Stop,
}

impl Press {
    fn run(&self, cx: &mut App) {
        match self {
            Self::Look => updates::look(cx),
            Self::Fetch(update) => updates::fetch(update.clone(), cx),
            Self::Install(update) => updates::install(update.clone(), cx),
            Self::Page(page) => cx.open_url(page),
            Self::Stop => updates::stop(cx),
        }
    }
}

fn buttons(step: &UpdateStep) -> Vec<(&'static str, Press)> {
    match step {
        UpdateStep::Quiet | UpdateStep::Newest | UpdateStep::Failed(_, None) => vec![("updates.look", Press::Look)],
        UpdateStep::Looking | UpdateStep::Fetching(..) | UpdateStep::Waiting(_) => vec![("updates.stop", Press::Stop)],
        UpdateStep::Known(update) | UpdateStep::Failed(_, Some(update)) => {
            let page = ("updates.page", Press::Page(update.page.clone()));
            match update.state {
                UpdateState::OnItsPage => vec![page],
                UpdateState::Found => vec![page, ("updates.fetch", Press::Fetch(update.clone()))],
                UpdateState::Fetched => vec![page, ("updates.install", Press::Install(update.clone()))],
            }
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/settings/updates.rs"]
mod tests;
