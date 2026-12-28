//! Two items want one name: both side by side, and what to do.

use std::{path::PathBuf, sync::Arc, time::SystemTime};

use backend_core::{
    items::ItemKind,
    operations::{
        Stamp,
        conflicts::{Answer, Conflict},
    },
};
use backend_engine::{
    Running,
    media::{Picture, Wanted},
    operations::{Reply, Task},
};
use gpui::{
    AnyElement, App, ClickEvent, Context, FontWeight, IntoElement, ObjectFit, RenderImage, Role, WeakEntity, Window,
    div, img, prelude::*, px,
};
use gpui_component::{WindowExt, dialog::DialogId};

use super::{
    Transfers,
    parts::{sheet, text, word},
    words,
};
use crate::{
    app::Backend,
    files::file_icon,
    preview::to_image,
    ui::{
        controls::{component_icon, pressable, quiet, text_button},
        icons::{self, icon},
        text::{size, t, t_with},
        theme::{colors, letters},
        touch,
    },
};

const WIDTH: f32 = 600.;
const PICTURE: f32 = 128.;
/// Longest side of the two pictures, in pixels.
const EDGE: u32 = 512;

/// An open question.
pub struct Asked {
    conflict: Conflict,
    /// Open questions, with this one.
    waiting: usize,
    for_good: bool,
    same_for_the_rest: bool,
    /// Of the incoming and of the existing item.
    pub(super) pictures: [Option<Arc<RenderImage>>; 2],
    _reader: gpui::Task<()>,
}

impl Asked {
    pub fn new(id: usize, conflict: Conflict, waiting: usize, for_good: bool, cx: &mut Context<Transfers>) -> Self {
        let wanted = |id, path: &PathBuf, stamp: &Stamp| {
            let wanted = Wanted { id, path: path.clone(), size: stamp.size, modified: stamp.modified };
            (stamp.kind == ItemKind::File).then_some(wanted)
        };
        let sides = [wanted(0, &conflict.from, &conflict.incoming), wanted(1, &conflict.to, &conflict.existing)];
        // Without a picture the item has its icon, so a problem here needs no message.
        let reading = Backend::engine(cx).media.thumbnails(sides.into_iter().flatten().collect(), EDGE).ok();
        let reader = cx.spawn(async move |this, cx| {
            if let Some(reading) = reading {
                read_pictures(&reading, id, &this, cx).await;
            }
        });
        Self { conflict, waiting, for_good, same_for_the_rest: false, pictures: [None, None], _reader: reader }
    }

    /// Gives the pictures' memory on the graphics card back.
    pub fn free(self, window: &mut Window, cx: &mut App) {
        for picture in self.pictures.into_iter().flatten() {
            cx.drop_image(picture, Some(window));
        }
    }
}

async fn read_pictures(
    reading: &Running<(usize, Picture)>,
    id: usize,
    this: &WeakEntity<Transfers>,
    cx: &mut gpui::AsyncApp,
) {
    while let Some((side, picture)) = reading.next().await {
        let Some(image) = to_image(picture) else { continue };
        // The window may be closed by now.
        let _ = this.update(cx, |this, cx| {
            let asked = this.work(id).and_then(|work| work.conflict.as_mut());
            if let Some(place) = asked.and_then(|asked| asked.pictures.get_mut(side)) {
                *place = Some(image);
                cx.notify();
            }
        });
    }
}

/// The same rule as the answer "keep only the newer one": USB drives round dates to 2 seconds.
fn is_newer(one: &Stamp, other: &Stamp) -> bool {
    match (one.modified, other.modified) {
        (Some(one), Some(other)) => one.duration_since(other).is_ok_and(|by| by.as_secs() >= 2),
        _ => false,
    }
}

/// Shows the open question of the work with this id. Escape puts it off: the panel still has it.
pub fn open(view: WeakEntity<Transfers>, id: usize, window: &mut Window, cx: &mut App) -> DialogId {
    window.open_dialog(cx, move |dialog, _, cx| {
        let drawn = view.update(cx, |view, cx| {
            let asked = view.works.iter().find(|work| work.id == id)?.conflict.as_ref()?;
            Some((
                t_with("transfers.conflict.title", words::name(&asked.conflict.to)),
                view.draw_conflict(id, asked, cx),
            ))
        });
        // It is answered, and the dialog is on its way out.
        let Ok(Some((title, inside))) = drawn else { return dialog };
        let view = view.clone();
        sheet(dialog, WIDTH, 26., title, inside, cx)
            .margin_top(px(170.))
            .overlay_closable(false)
            .on_ok(|_, _, _| false)
            .on_cancel(move |_, _, cx| {
                // The window may be closing.
                let _ = view.update(cx, |view, cx| view.put_off(id, cx));
                true
            })
    })
}

impl Transfers {
    fn draw_conflict(&self, id: usize, asked: &Asked, cx: &Context<Self>) -> AnyElement {
        let button = |answer: Answer, name: &'static str, label: &'static str, icon: &str| {
            text_button(name, t(label), answer == Answer::KeepBoth, cx)
                .icon(component_icon(icon))
                // At least as wide as its words, so that none are cut.
                .flex_auto()
                .min_w(px(110.))
                .debug_selector(move || name.into())
                .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    // The second half of a double click would answer the next question before anyone read it.
                    if event.click_count() > 1 {
                        return;
                    }
                    let asked = this.work(id).and_then(|work| work.conflict.as_ref());
                    let Some(same_for_the_rest) = asked.map(|asked| asked.same_for_the_rest) else { return };
                    this.answer(id, Reply::Conflict { answer, same_for_the_rest }, window, cx);
                }))
        };
        let replace = if asked.for_good { "transfers.conflict.replace_for_good" } else { "transfers.conflict.replace" };
        let answers = [
            button(Answer::KeepBoth, "transfers-keep-both", "transfers.conflict.keep_both", "copy"),
            button(Answer::Replace, "transfers-replace", replace, "replace"),
            button(Answer::Skip, "transfers-skip", "transfers.conflict.skip", "skip"),
            button(Answer::NewerOnly, "transfers-newer", "transfers.conflict.newer", "history"),
        ];
        let (incoming, existing) = (&asked.conflict.incoming, &asked.conflict.existing);
        let title = t_with("transfers.conflict.title", words::name(&asked.conflict.to));
        div()
            .debug_selector(|| "transfers-conflict".into())
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(
                text("transfers-conflict-title", title)
                    .truncate()
                    .text_size(letters(20., cx))
                    .font_weight(FontWeight(680.)),
            )
            .child(
                div()
                    .flex()
                    .gap(px(14.))
                    .child(side("transfers.conflict.incoming", incoming, is_newer(incoming, existing), asked, 0, cx))
                    .child(side("transfers.conflict.existing", existing, is_newer(existing, incoming), asked, 1, cx)),
            )
            // In a narrow window the answers go below each other.
            .child(div().flex().flex_wrap().gap(px(10.)).children(answers))
            .child(self.draw_rest(id, asked, cx))
            .into_any_element()
    }

    /// Whether the answer counts for the others too, when there can be others, and the way out of all of them.
    fn draw_rest(&self, id: usize, asked: &Asked, cx: &Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let is_on = asked.same_for_the_rest;
        let is_only = self.works.iter().find(|work| work.id == id).is_some_and(|work| match &work.task {
            Task::Copy { items, .. } | Task::Move { items, .. } => *items == [asked.conflict.from.clone()],
            _ => false,
        });
        // More of them may still be found.
        let label = match asked.waiting {
            0 | 1 => t("transfers.conflict.same").to_string(),
            more => t_with("transfers.conflict.same_many", more - 1),
        };
        let same = pressable("transfers-same", label.clone(), cx)
            .role(Role::CheckBox)
            .aria_toggled(is_on.into())
            .debug_selector(|| "transfers-same".into())
            .flex_1()
            .min_w_0()
            .min_h(px(touch::target(30.)))
            .gap(px(11.))
            .rounded(px(9.))
            .cursor_pointer()
            .font_weight(FontWeight(520.))
            .child(
                div()
                    .size(px(20.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .when(!is_on, |square| square.border_2().border_color(colors.muted))
                    .when(is_on, |square| {
                        square.bg(colors.accent).child(icon("check", px(15.)).text_color(colors.on_accent))
                    }),
            )
            .child(div().min_w_0().truncate().child(label))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(asked) = this.work(id).and_then(|work| work.conflict.as_mut()) {
                    asked.same_for_the_rest = !asked.same_for_the_rest;
                    cx.notify();
                }
            }));
        let stop = t(if is_only { "transfers.cancel" } else { "transfers.cancel_all" });
        let stop = word("transfers-stop", stop, stop, cx)
            .debug_selector(|| "transfers-stop".into())
            .on_click(cx.listener(move |this, _, window, cx| this.close(id, window, cx)));
        div().flex().items_center().justify_end().gap(px(11.)).children((!is_only).then_some(same)).child(stop)
    }
}

fn side(
    title: &'static str,
    stamp: &Stamp,
    newer: bool,
    asked: &Asked,
    at: usize,
    cx: &App,
) -> impl IntoElement + use<> {
    let colors = colors(cx);
    let picture = match &asked.pictures[at] {
        Some(picture) => {
            img(picture.clone()).size_full().rounded(px(9.)).object_fit(ObjectFit::Cover).into_any_element()
        }
        None if stamp.kind == ItemKind::Folder => icons::folder(px(64.), cx).into_any_element(),
        None => file_icon(&asked.conflict.to, 64., cx),
    };
    let path = if at == 0 { &asked.conflict.from } else { &asked.conflict.to };
    let size = if stamp.kind == ItemKind::Folder { t("transfers.folder").into() } else { size(stamp.size) };
    let date = words::changed(stamp.modified, SystemTime::now());
    let newer = newer.then(|| t("transfers.conflict.is_newer"));
    let heard = [Some(t(title)), newer].into_iter().flatten().collect::<Vec<_>>().join(", ");
    let folder = path.parent().map(|folder| folder.display().to_string()).unwrap_or_default();
    div()
        .id(("transfers-side", at))
        .debug_selector(move || format!("transfers-side-{at}"))
        .role(Role::Group)
        .aria_label(format!("{heard}: {size}. {date}. {}", words::folder(path)))
        .tooltip(move |window, cx| gpui_component::tooltip::Tooltip::new(folder.clone()).build(window, cx))
        .flex_1()
        .min_w_0()
        .p(px(12.))
        .rounded(px(14.))
        .bg(quiet(cx))
        .child(div().h(px(PICTURE)).flex().items_center().justify_center().child(picture))
        .child(div().pt(px(12.)).font_weight(FontWeight(640.)).child(t(title)))
        .child(
            div().flex().gap(px(8.)).text_size(letters(13., cx)).text_color(colors.muted).child(date).children(
                newer.map(|word| div().text_color(colors.accent_text).font_weight(FontWeight(640.)).child(word)),
            ),
        )
        .child(div().text_size(letters(13., cx)).text_color(colors.muted).child(size))
}
