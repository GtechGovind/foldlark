//! The panel beside the files: what is inside the selected file, and the facts about it.

use std::{sync::Arc, time::SystemTime};

use backend_core::{
    actions::ActionId,
    items::{Item, ItemKind, ItemPath},
    navigation::Place,
};
use backend_engine::media::{Media, Picture, Preview, Wanted};
use gpui::{
    AnyElement, Context, IntoElement, ObjectFit, ParentElement, RenderImage, Role, SharedString, Styled, StyledImage,
    Task, Window, div, img, prelude::*, px,
};
use gpui_component::button::Button;

use super::{MainWindow, words::place_name};
use crate::{
    app::Backend,
    files::words::{Kind, date, size_of, type_of},
    preview::{draw, to_image},
    ui::{
        controls::component_icon,
        icons,
        text::{number, size, t, t_with},
        theme::{MONO, colors},
    },
};

const WIDTH: f32 = 272.;
/// In a smaller window the files need the room.
const WINDOW: f32 = 1000.;
const PICTURE: f32 = 168.;
/// A text needs more room to be of use.
const TEXT: f32 = 300.;
/// Letters in a row of text, and the rows that fit.
const COLUMNS: usize = 33;
const ROWS: usize = 17;
/// Sharp enough for this panel at twice the usual size.
const EDGE: u32 = 512;

/// What to show of a file.
enum Inside {
    Image(Arc<RenderImage>),
    /// The first rows.
    Text(SharedString),
}

/// The first look at the selected file.
#[derive(Default)]
pub struct Details {
    of: Option<(ItemPath, Option<SystemTime>)>,
    inside: Option<Inside>,
    /// Dropping it stops the loading.
    reader: Option<Task<()>>,
}

impl MainWindow {
    fn details_fit(&self, window: &Window, cx: &Context<Self>) -> bool {
        f32::from(window.viewport_size().width) >= WINDOW
            && self.active_pane().is_some_and(|pane| pane.shown_folder().is_some())
            && Backend::engine(cx).settings.read(|settings| settings.show_details)
    }

    /// Looks into the file when another one is selected.
    pub(super) fn details_follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self.active_pane().and_then(|pane| pane.shown_folder()?.read(cx).only_selected());
        let selected = selected.filter(|_| self.details_fit(window, cx));
        let of = selected.as_ref().map(|(path, item)| (path.clone(), item.modified));
        if of == self.details.of {
            return;
        }
        if let Some(Inside::Image(old)) = std::mem::take(&mut self.details).inside {
            cx.drop_image(old, Some(window));
        }
        self.details.of = of;
        let Some((path, item)) = selected else { return };
        // Reading a file that is only in the cloud would download it.
        if item.cloud_only || item.kind == ItemKind::Folder {
            return;
        }
        let has_thumbnail = Kind::of(&item).has_thumbnail();
        let wanted = Wanted { id: 0, path, size: item.size, modified: item.modified };
        let media = Backend::engine(cx).media;
        self.details.reader = Some(cx.spawn(async move |this, cx| {
            // Without either, the drawn icon stays.
            let Some(found) = look_inside(&media, wanted, has_thumbnail).await else { return };
            let inside = match found {
                Found::Text(text) => Some(Inside::Text(text)),
                Found::Picture(picture) => to_image(picture).map(Inside::Image),
                Found::Drawing(svg) => cx.update(|cx| draw(svg.into(), EDGE, cx)).await.map(Inside::Image),
            };
            // The window may be closed by now.
            let _ = this.update(cx, |this, cx| {
                this.details.inside = inside;
                cx.notify();
            });
        }));
    }

    pub(super) fn details_panel(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.details_fit(window, cx) {
            return None;
        }
        let pane = self.active_pane()?;
        let folder = pane.shown_folder()?.read(cx);
        let facts = folder.facts();
        let colors = colors(cx);
        let panel = div()
            .id("details")
            .role(Role::Complementary)
            .aria_label(t("window.details"))
            .w(px(WIDTH))
            .flex_none()
            .p(px(18.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .overflow_y_scroll()
            .bg(colors.panel)
            .border_l_1()
            .border_color(colors.line);
        let is_text = matches!(self.details.inside, Some(Inside::Text(_)));
        let frame = div()
            .h(px(if is_text { TEXT } else { PICTURE }))
            .flex_none()
            .rounded(px(10.))
            .overflow_hidden()
            .bg(colors.background)
            .flex()
            .items_center()
            .justify_center();
        let Some((_, item)) = folder.only_selected() else {
            let place = &self.active_panes()?.active().current().place;
            let (name, text) = if facts.selected > 1 {
                (t_with("window.selected", number(facts.selected)), size(facts.selected_size))
            } else {
                (place_name(place, &self.sidebar.drives), count(facts.shown))
            };
            let sign = match place {
                Place::RecycleBin => icons::icon("trash", px(60.)).text_color(colors.muted).into_any_element(),
                _ => icons::folder(px(76.), cx).into_any_element(),
            };
            return Some(panel.child(frame.child(sign)).child(title(name, text, cx)).into_any_element());
        };
        let inside = match &self.details.inside {
            Some(Inside::Image(image)) => {
                img(image.clone()).size_full().object_fit(ObjectFit::ScaleDown).into_any_element()
            }
            Some(Inside::Text(text)) => div()
                .size_full()
                .p(px(12.))
                .font_family(MONO)
                .text_size(px(11.))
                .line_height(px(16.))
                .child(text.clone())
                .into_any_element(),
            None if item.kind == ItemKind::Folder => icons::folder(px(76.), cx).into_any_element(),
            None => icons::file(Kind::of(&item).color(&colors), px(76.)).into_any_element(),
        };
        let offset = Backend::engine(cx).files.clock_offset();
        Some(
            panel
                .child(frame.child(inside))
                .child(title(item.name.clone(), type_of(&item), cx))
                .child(facts_of(&item, offset, cx))
                .child(div().flex_1())
                .when(item.kind == ItemKind::File, |panel| {
                    panel.child(
                        Button::new("quick-preview")
                            .outline()
                            .icon(component_icon("eye"))
                            .label(t("window.quick_preview"))
                            .h(px(36.))
                            .rounded(px(8.))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.run_action(ActionId::Preview, window, cx);
                            })),
                    )
                })
                .into_any_element(),
        )
    }
}

enum Found {
    Picture(Picture),
    /// An SVG file.
    Drawing(Vec<u8>),
    Text(SharedString),
}

/// The small picture of Windows, or else the beginning of the file.
async fn look_inside(media: &Media, file: Wanted, has_thumbnail: bool) -> Option<Found> {
    let path = file.path.clone();
    if has_thumbnail
        && let Ok(pictures) = media.thumbnails(vec![file], EDGE)
        && let Some((_, picture)) = pictures.next().await
    {
        return Some(Found::Picture(picture));
    }
    match media.preview(path, EDGE, COLUMNS).ok()?.next().await? {
        Preview::Small(picture) | Preview::Sharp(picture) => Some(Found::Picture(picture)),
        Preview::Drawing(svg) => Some(Found::Drawing(svg)),
        Preview::Text(_, rows) if !rows.rows.is_empty() => {
            let rows: Vec<&str> = rows.rows.iter().take(ROWS).map(|row| &*row.text).collect();
            Some(Found::Text(rows.join("\n").into()))
        }
        _ => None,
    }
}

fn count(items: usize) -> String {
    match items {
        0 => t("window.items.none").into(),
        1 => t("window.items.one").into(),
        _ => t_with("window.items.many", number(items)),
    }
}

fn title(name: String, text: String, cx: &Context<MainWindow>) -> impl IntoElement + use<> {
    div()
        .child(div().text_size(px(16.)).font_weight(gpui::FontWeight(600.)).child(name))
        .child(div().pt(px(3.)).text_size(px(13.)).text_color(colors(cx).muted).child(text))
}

fn facts_of(item: &Item, offset: i64, cx: &Context<MainWindow>) -> impl IntoElement + use<> {
    let muted = colors(cx).muted;
    let facts =
        [("files.column.size", size_of(item)), ("files.column.date", date(item.modified, SystemTime::now(), offset))];
    div().flex().flex_col().gap(px(9.)).text_size(px(13.)).children(
        facts.into_iter().filter(|(_, fact)| !fact.is_empty()).map(|(name, fact)| {
            div()
                .flex()
                .gap(px(18.))
                .child(div().w(px(64.)).flex_none().text_color(muted).child(t(name)))
                .child(div().flex_1().min_w_0().child(fact))
        }),
    )
}
