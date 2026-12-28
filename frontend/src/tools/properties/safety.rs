//! The page about trust: who signed a program, and who can do what with the item.

use backend_engine::security::{Access, Level, Right, Signature, Trust};
use gpui::{AnyElement, App, Context, IntoElement, Role, Window, div, prelude::*, px};

use super::{
    Properties,
    draw::{fact, note},
};
use crate::{
    app::Backend,
    files::words::pretends,
    menus, transfers,
    ui::{
        controls::text_button,
        icons::icon,
        text::{t, t_with},
        theme::colors,
    },
};

/// What is known about the safety of the one item.
#[derive(Default)]
pub enum Safety {
    /// Asked when the page is opened, because names of accounts can come from a network.
    #[default]
    NotAsked,
    Reading,
    Known(Trust),
    Failed(&'static str),
}

impl Properties {
    /// Call it when the page is opened.
    pub(super) fn read_safety(&mut self, window: &Window, cx: &mut Context<Self>) {
        let (Safety::NotAsked, [item]) = (&self.safety, self.items.as_slice()) else { return };
        let reading = Backend::engine(cx).security.read(item.clone());
        self.safety = Safety::Reading;
        self.safety_reader = cx.spawn_in(window, async move |this, cx| {
            let read = match reading {
                Ok(reading) => reading.next().await.unwrap_or(Err("failed")),
                Err(_) => Err("failed"),
            };
            // The window may be closed by now.
            let _ = this.update(cx, |this, cx| {
                this.safety = read.map_or_else(Safety::Failed, Safety::Known);
                cx.notify();
            });
        });
    }

    pub(super) fn safety_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let trust = match &self.safety {
            Safety::NotAsked | Safety::Reading => return note("properties.reading", cx).into_any_element(),
            Safety::Failed(code) => return self.problem(code, cx).into_any_element(),
            Safety::Known(trust) => trust,
        };
        let signature = trust.signature.as_ref().map(|signature| {
            let (is_bad, text) = signed(signature);
            let line = fact("properties.signature", text, cx);
            if is_bad { line.child(icon("warning", px(20.)).text_color(colors(cx).danger)) } else { line }
        });
        div().children(signature).child(self.rights(&trust.access, cx)).into_any_element()
    }

    fn rights(&self, access: &Access, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mine = fact("properties.rights.mine", t(can(access.mine)), cx);
        let owner = access.owner.clone().map(|owner| fact("properties.rights.owner", owner, cx));
        let all = access.is_open_to_all.then(|| fact("properties.rights.all", t(can(Level::Everything)), cx));
        let lines: Vec<_> = access.rights.iter().enumerate().map(|(at, right)| person(at, right, cx)).collect();
        let change = self.items.first().map(|item| {
            let (item, run) = (item.clone(), self.run.clone());
            // Windows' own window has the page for it, and asks for an administrator when one is needed.
            text_button("rights-change", t("properties.rights.change"), false, cx)
                .debug_selector(|| "rights-change".into())
                .on_click(move |_, window, cx| {
                    menus::show_windows_properties(item.clone(), run.clone(), window, cx);
                })
        });
        div()
            .child(mine)
            .children(owner)
            .child(div().h(px(10.)))
            .children(all)
            .children(lines)
            .child(div().flex().pt(px(12.)).children(change))
    }
}

/// Whether it is bad news, and what to say.
fn signed(signature: &Signature) -> (bool, String) {
    match signature {
        Signature::None => (false, t("properties.signature.none").into()),
        Signature::Valid { signer } => (false, signer.clone()),
        Signature::NotValid { signer: Some(signer) } => (true, t_with("properties.signature.bad", signer)),
        Signature::NotValid { signer: None } => (true, t("properties.signature.unknown").into()),
    }
}

fn person(at: usize, right: &Right, cx: &App) -> impl IntoElement + use<> {
    let name = if right.is_unknown { t_with("properties.rights.gone", &right.name) } else { right.name.clone() };
    let what = match (right.can, right.cannot) {
        (can_do, Level::Nothing) => t(can(can_do)).to_owned(),
        (Level::Nothing, cannot) => t_with("properties.rights.cannot", t(can(cannot))),
        (can_do, cannot) => format!("{}. {}", t(can(can_do)), t_with("properties.rights.cannot", t(can(cannot)))),
    };
    let colors = colors(cx);
    div()
        .id(("right", at))
        .role(Role::Label)
        .aria_label(format!("{name}: {what}"))
        .flex()
        .items_center()
        .gap(px(12.))
        .min_h(px(36.))
        .child(icon(if right.is_user { "user" } else { "users" }, px(18.)).text_color(colors.muted))
        .child(div().flex_1().min_w_0().truncate().child(name))
        .child(div().text_color(colors.muted).child(what))
}

fn can(level: Level) -> &'static str {
    match level {
        Level::Nothing => "properties.rights.nothing",
        Level::Little => "properties.rights.little",
        Level::Write => "properties.rights.write",
        Level::Read => "properties.rights.read",
        Level::Change => "properties.rights.edit",
        Level::Everything => "properties.rights.everything",
    }
}

/// The warning about a name that pretends, for a line on the first page.
pub(super) fn warning(item: &std::path::Path, cx: &App) -> Option<impl IntoElement + use<>> {
    let text = pretends(&transfers::name(item))?;
    Some(
        div()
            .id("properties-pretends")
            .debug_selector(|| "properties-pretends".into())
            .role(Role::Alert)
            .aria_label(text)
            .flex()
            .items_center()
            .gap(px(12.))
            .min_h(px(38.))
            .child(icon("warning", px(20.)).text_color(colors(cx).danger))
            .child(div().flex_1().min_w_0().child(text)),
    )
}
