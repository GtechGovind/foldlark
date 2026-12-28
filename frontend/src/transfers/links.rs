//! Asks which kind of link to make, with one line on what each kind means.

use std::rc::Rc;

use backend_core::{items::ItemPath, operations::LinkKind};
use backend_engine::operations::Task;
use gpui::{
    App, AppContext, Context, FocusHandle, FontWeight, IntoElement, Render, SharedString, Window, div, prelude::*, px,
};
use gpui_component::WindowExt;

use super::{
    Transfers,
    parts::{keep_enter, sheet, text},
    words,
};
use crate::{
    app::Backend,
    ui::{
        controls::pressable,
        icons::icon,
        text::{t, t_with},
        theme::{colors, sizes},
    },
};

const WIDTH: f32 = 500.;
const ROW: f32 = 62.;

/// Hears the chosen kind.
type Chosen = Rc<dyn Fn(LinkKind, &mut Window, &mut App)>;

pub struct Links {
    title: SharedString,
    chosen: Chosen,
    /// Each kind, and a text for why it cannot be made. Empty while the drive is asked.
    kinds: Vec<(LinkKind, Option<&'static str>)>,
    has_failed: bool,
    /// On the shortcut, which can always be made.
    first: FocusHandle,
    // Dropping it stops the work.
    _asking: Option<gpui::Task<()>>,
}

impl Transfers {
    /// Asks for the kind of link, then makes one to each of `items` in the folder `to`.
    pub fn choose_link(&mut self, items: Vec<ItemPath>, to: ItemPath, window: &mut Window, cx: &mut Context<Self>) {
        if items.is_empty() {
            return;
        }
        let title: SharedString = t_with("transfers.link", words::some(&items)).into();
        let asking = Backend::engine(cx).operations.link_kinds(items.clone(), to.clone());
        let this = cx.weak_entity();
        let chosen: Chosen = Rc::new(move |kind, window: &mut Window, cx: &mut App| {
            window.close_dialog(cx);
            let task = Task::Link { items: items.clone(), to: to.clone(), kind };
            // The window may be closing.
            let _ = this.update(cx, |this, cx| this.begin(task, cx));
        });
        let links = cx.new(|cx| {
            let has_failed = asking.is_err();
            let asking = asking.ok().map(|job| {
                cx.spawn_in(window, async move |this, cx| {
                    let kinds = job.next().await;
                    // The dialog may be closed by now.
                    let _ = this.update_in(cx, |this: &mut Links, window, cx| {
                        this.has_failed = kinds.is_none();
                        let why = |(kind, code): (LinkKind, Option<&str>)| (kind, code.map(reason));
                        this.kinds = kinds.into_iter().flatten().map(why).collect();
                        this.first.focus(window, cx);
                        cx.notify();
                    });
                })
            });
            Links {
                title: title.clone(),
                chosen,
                kinds: Vec::new(),
                has_failed,
                first: cx.focus_handle().tab_index(0).tab_stop(true),
                _asking: asking,
            }
        });
        window.open_dialog(cx, move |dialog, _, cx| {
            sheet(dialog, WIDTH, 0., title.clone(), links.clone(), cx).centered()
        });
    }
}

/// Its name, what it means and its name in a test.
fn meaning(kind: LinkKind) -> (&'static str, &'static str, &'static str) {
    match kind {
        LinkKind::Shortcut => ("transfers.link.shortcut", "transfers.link.shortcut.why", "transfers-link-shortcut"),
        LinkKind::Symbolic => ("transfers.link.symbolic", "transfers.link.symbolic.why", "transfers-link-symbolic"),
        LinkKind::Junction => ("transfers.link.junction", "transfers.link.junction.why", "transfers-link-junction"),
        LinkKind::Hard => ("transfers.link.hard", "transfers.link.hard.why", "transfers-link-hard"),
    }
}

fn reason(code: &str) -> &'static str {
    t(match code {
        "needs_rights" => "transfers.link.no.needs_rights",
        "only_folders" => "transfers.link.no.only_folders",
        "only_files" => "transfers.link.no.only_files",
        "only_this_pc" => "transfers.link.no.only_this_pc",
        "same_drive" => "transfers.link.no.same_drive",
        _ => "transfers.link.no.drive_cannot",
    })
}

impl Links {
    fn draw_kind(&self, kind: LinkKind, refused: Option<&'static str>, cx: &Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let (name, why, id) = meaning(kind);
        let (name, why) = (t(name), refused.unwrap_or(t(why)));
        let chosen = self.chosen.clone();
        pressable(id, format!("{name}. {why}"), cx)
            .debug_selector(move || id.into())
            .when(kind == LinkKind::Shortcut, |row| row.track_focus(&self.first))
            .h(px(ROW))
            .w_full()
            .gap(px(14.))
            .px(px(14.))
            .rounded(px(12.))
            .child(icon("link", px(20.)).text_color(colors.muted))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().font_weight(FontWeight(560.)).child(name))
                    .child(div().text_size(px(sizes(cx).text - 2.)).text_color(colors.muted).child(why)),
            )
            .map(|row| match refused {
                // Its label says why, so it can still be reached.
                Some(_) => row.opacity(0.5),
                None => row.cursor_pointer().hover(|row| row.bg(colors.selected)).on_click(move |_, window, cx| {
                    let chosen = chosen.clone();
                    // Later, because choosing closes this dialog.
                    window.defer(cx, move |window, cx| chosen(kind, window, cx));
                }),
            })
    }
}

impl Render for Links {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = colors(cx).muted;
        let rows: Vec<_> = self.kinds.iter().map(|(kind, refused)| self.draw_kind(*kind, *refused, cx)).collect();
        let nothing =
            rows.is_empty().then(|| t(if self.has_failed { "transfers.link.failed" } else { "transfers.preparing" }));
        div()
            .debug_selector(|| "transfers-links".into())
            .on_key_down(keep_enter)
            .flex()
            .flex_col()
            .child(
                text("transfers-links-title", self.title.clone())
                    .px(px(26.))
                    .pt(px(22.))
                    .pb(px(10.))
                    .text_size(px(18.))
                    .font_weight(FontWeight(680.)),
            )
            .child(
                div()
                    // As high as it will be, so nothing moves when the kinds arrive.
                    .min_h(px(LinkKind::ALL.len() as f32 * ROW + 14.))
                    .px(px(12.))
                    .pb(px(14.))
                    .flex()
                    .flex_col()
                    .children(rows)
                    .children(nothing.map(|words| text("transfers-links-nothing", words).p(px(14.)).text_color(muted))),
            )
    }
}

#[cfg(test)]
#[path = "../../tests/unit/transfers/links.rs"]
mod tests;
