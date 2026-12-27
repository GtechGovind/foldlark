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
    operations::Reply,
};
use gpui::{App, ClickEvent, Context, IntoElement, ObjectFit, RenderImage, Role, Window, div, img, prelude::*, px};
use gpui_component::{
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
};
use image::{Frame, RgbaImage};

use super::{Transfers, words};
use crate::{
    app::Backend,
    ui::{icons, text::t, theme::colors},
};

/// Longest side of the two pictures, in pixels.
const EDGE: u32 = 256;

/// An open question.
pub struct Asked {
    conflict: Conflict,
    /// Open questions, with this one.
    waiting: usize,
    for_good: bool,
    same_for_the_rest: bool,
    /// Of the incoming and of the existing item.
    pictures: [Option<Arc<RenderImage>>; 2],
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
    this: &gpui::WeakEntity<Transfers>,
    cx: &mut gpui::AsyncApp,
) {
    while let Some((side, picture)) = reading.next().await {
        let Some(image) = to_image(picture) else { continue };
        // The window may be closed by now.
        let _ = this.update(cx, |this, cx| {
            let asked = this.work(id).and_then(|work| work.conflict.as_mut());
            if let Some(place) = asked.and_then(|asked| asked.pictures.get_mut(side)) {
                *place = Some(Arc::new(image));
                cx.notify();
            }
        });
    }
}

/// `None` only when there are fewer pixels than the size says.
pub(super) fn to_image(picture: Picture) -> Option<RenderImage> {
    let pixels = RgbaImage::from_raw(picture.width, picture.height, picture.pixels)?;
    Some(RenderImage::new(vec![Frame::new(pixels)]))
}

/// The same rule as the answer "keep only the newer one": USB drives round dates to 2 seconds.
fn is_newer(one: &Stamp, other: &Stamp) -> bool {
    match (one.modified, other.modified) {
        (Some(one), Some(other)) => one.duration_since(other).is_ok_and(|by| by.as_secs() >= 2),
        _ => false,
    }
}

impl Transfers {
    pub(super) fn draw_conflict(&self, id: usize, asked: &Asked, cx: &Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let name = words::name(&asked.conflict.to);
        let title = match asked.waiting {
            0 | 1 => words::fill("transfers.conflict.title", &[&name]),
            more => words::fill("transfers.conflict.title_many", &[&name, &(more - 1)]),
        };
        let button = |answer: Answer, name: &'static str, label: &'static str| {
            Button::new(name).h(px(36.)).label(t(label)).debug_selector(move || name.into()).on_click(cx.listener(
                move |this, event: &ClickEvent, window, cx| {
                    // The second half of a double click would answer the next question before anyone read it.
                    if event.click_count() > 1 {
                        return;
                    }
                    let asked = this.work(id).and_then(|work| work.conflict.as_ref());
                    let Some(same_for_the_rest) = asked.map(|asked| asked.same_for_the_rest) else { return };
                    this.answer(id, Reply::Conflict { answer, same_for_the_rest }, window, cx);
                },
            ))
        };
        let replace = if asked.for_good { "transfers.conflict.replace_for_good" } else { "transfers.conflict.replace" };
        let same = cx.listener(move |this, checked: &bool, _, cx| {
            if let Some(asked) = this.work(id).and_then(|work| work.conflict.as_mut()) {
                asked.same_for_the_rest = *checked;
                cx.notify();
            }
        });
        let answers = div()
            .flex_1()
            .min_w(px(250.))
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(8.))
            .child(button(Answer::Replace, "transfers-replace", replace).primary())
            .child(button(Answer::KeepBoth, "transfers-keep-both", "transfers.conflict.keep_both").outline())
            .child(button(Answer::Skip, "transfers-skip", "transfers.conflict.skip").outline())
            .child(button(Answer::NewerOnly, "transfers-newer", "transfers.conflict.newer").outline())
            .child(
                Checkbox::new("transfers-same")
                    .label(t("transfers.conflict.same"))
                    .checked(asked.same_for_the_rest)
                    .min_h(px(28.))
                    .debug_selector(|| "transfers-same".into())
                    .on_change(same),
            );
        let (incoming, existing) = (&asked.conflict.incoming, &asked.conflict.existing);
        div()
            .id(("transfers-conflict", id))
            .debug_selector(|| "transfers-conflict".into())
            .role(Role::Group)
            .aria_label(title.clone())
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .rounded(px(14.))
            .border_1()
            .border_color(colors.line)
            .bg(colors.panel)
            .child(div().text_size(px(16.)).truncate().child(title))
            .child(
                div()
                    .flex()
                    // In a narrow window the answers go below.
                    .flex_wrap()
                    .gap(px(12.))
                    .child(side("transfers.conflict.incoming", incoming, is_newer(incoming, existing), asked, 0, cx))
                    .child(side("transfers.conflict.existing", existing, is_newer(existing, incoming), asked, 1, cx))
                    .child(answers),
            )
            .child(div().text_size(px(13.)).text_color(colors.muted).child(t("transfers.conflict.goes_on")))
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
        Some(picture) => img(picture.clone()).size_full().object_fit(ObjectFit::Contain).into_any_element(),
        None if stamp.kind == ItemKind::Folder => icons::folder(px(56.), cx).into_any_element(),
        None => icons::file(colors.document, px(56.)).into_any_element(),
    };
    let path = if at == 0 { &asked.conflict.from } else { &asked.conflict.to };
    let size = if stamp.kind == ItemKind::Folder { t("transfers.folder").into() } else { words::size(stamp.size) };
    let date = words::changed(stamp.modified, SystemTime::now());
    let folder = words::folder(path);
    div()
        .id(("transfers-side", at))
        .role(Role::Group)
        .aria_label(match newer {
            true => format!("{}, {}: {size}. {date}. {folder}", t(title), t("transfers.conflict.is_newer")),
            false => format!("{}: {size}. {date}. {folder}", t(title)),
        })
        .flex_1()
        .min_w(px(150.))
        .p(px(12.))
        .flex()
        .flex_col()
        .gap(px(6.))
        .rounded(px(12.))
        .border_1()
        .border_color(if newer { colors.accent } else { colors.line })
        .child(div().flex().justify_between().child(t(title)).when(newer, |line| {
            line.child(div().text_color(colors.accent_text).child(t("transfers.conflict.is_newer")))
        }))
        .child(div().h(px(92.)).flex().items_center().justify_center().child(picture))
        .child(div().text_size(px(13.)).child(size))
        .child(div().text_size(px(13.)).text_color(colors.muted).truncate().child(date))
        .child(div().text_size(px(13.)).text_color(colors.muted).truncate().child(folder))
}
