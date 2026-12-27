//! Details inside files, such as title, artist and stars.

use backend_core::operations::edits::Field;
use backend_engine::properties::{Detail, Value};
use gpui::{AnyElement, Context, IntoElement, SharedString, div, prelude::*, px};
use gpui_component::input::Input;

use super::{
    Properties,
    draw::{fact, line, typing_box},
};
use crate::ui::{
    controls::pressable,
    icons::icon,
    text::{t, t_with},
    theme::colors,
};

const RATING: &str = "System.Rating";
const ARTIST: &str = "System.Music.Artist";
/// How Windows keeps one to five stars.
const STARS: [&str; 5] = ["1", "25", "50", "75", "99"];

/// Windows' names and ours. The first ones can be changed, the others are only shown.
const TABLE: [(&str, &str, Kind); 26] = [
    ("System.Title", "properties.detail.title", Kind::Text),
    ("System.Subject", "properties.detail.subject", Kind::Text),
    (RATING, "properties.detail.rating", Kind::Stars),
    (ARTIST, "properties.detail.artist", Kind::Text),
    ("System.Music.AlbumTitle", "properties.detail.album", Kind::Text),
    ("System.Music.AlbumArtist", "properties.detail.album_artist", Kind::Text),
    ("System.Music.Genre", "properties.detail.genre", Kind::Text),
    ("System.Music.TrackNumber", "properties.detail.track", Kind::Number),
    ("System.Media.Year", "properties.detail.year", Kind::Number),
    ("System.Keywords", "properties.detail.tags", Kind::Text),
    ("System.Author", "properties.detail.author", Kind::Text),
    ("System.Comment", "properties.detail.comment", Kind::Text),
    ("System.Copyright", "properties.detail.copyright", Kind::Text),
    ("System.Image.Dimensions", "properties.detail.dimensions", Kind::Shown),
    ("System.Photo.DateTaken", "properties.detail.taken", Kind::Shown),
    ("System.Photo.CameraModel", "properties.detail.camera", Kind::Shown),
    ("System.Media.Duration", "properties.detail.length", Kind::Shown),
    ("System.Audio.EncodingBitrate", "properties.detail.bitrate", Kind::Shown),
    ("System.Video.FrameWidth", "properties.detail.width", Kind::Shown),
    ("System.Video.FrameHeight", "properties.detail.height", Kind::Shown),
    ("System.Document.PageCount", "properties.detail.pages", Kind::Shown),
    ("System.Document.WordCount", "properties.detail.words", Kind::Shown),
    ("System.FileDescription", "properties.detail.description", Kind::Shown),
    ("System.Software.ProductName", "properties.detail.product", Kind::Shown),
    ("System.Company", "properties.detail.company", Kind::Shown),
    ("System.FileVersion", "properties.detail.version", Kind::Shown),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    Number,
    Stars,
    Shown,
}

/// What the engine reads.
pub static NAMES: [&str; TABLE.len()] = {
    let mut names = [""; TABLE.len()];
    let mut at = 0;
    while at < TABLE.len() {
        names[at] = TABLE[at].0;
        at += 1;
    }
    names
};

fn known(name: &str) -> Option<(&'static str, Kind)> {
    TABLE.iter().find(|(known, ..)| *known == name).map(|(_, label, kind)| (*label, *kind))
}

/// Whether it gets a box to type in.
pub fn is_text(name: &str) -> bool {
    matches!(known(name), Some((_, Kind::Text | Kind::Number)))
}

/// Whether Windows could not keep this.
pub fn is_wrong(field: &Field, wanted: Option<&str>) -> bool {
    let Field::Detail(name) = field else { return false };
    let is_number = known(name).is_some_and(|(_, kind)| kind == Kind::Number);
    is_number && wanted.is_some_and(|text| text.trim().parse::<u16>().is_err())
}

impl Properties {
    pub(super) fn detail(&self, detail: &Detail, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (label, kind) = known(detail.name)?;
        // For music Windows calls the artist an author too.
        let is_music = self.details.iter().flatten().any(|one| one.name == ARTIST && one.can_change);
        if is_music && matches!(detail.name, "System.Author" | "System.Subject") {
            return None;
        }
        let field = Field::Detail(detail.name.into());
        if detail.can_change && kind == Kind::Stars {
            return Some(self.stars(label, &field, cx).into_any_element());
        }
        if let Some(typing) = self.text_box(&field) {
            let input = Input::new(&typing.input).aria_label(t(label)).appearance(false).px_0().flex_1();
            let boxed = typing_box(cx).debug_selector(move || label.into()).child(input);
            return Some(line(label, cx).child(boxed).into_any_element());
        }
        let shown =
            if detail.value == Value::Different { t("properties.different").into() } else { detail.shown.clone() };
        (!shown.is_empty()).then(|| fact(label, shown, cx).into_any_element())
    }

    /// Pressing the last star again takes all away.
    fn stars(&self, label: &'static str, field: &Field, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let now = self.now(field).unwrap_or(Value::Same(None));
        let points = now.text().and_then(|text| text.parse::<u32>().ok()).unwrap_or(0);
        // As Windows counts: up to 12, 37, 62, 87 and 99 points.
        let count = if points == 0 { 0 } else { ((points + 12) / 25 + 1).min(5) as usize };
        let stars = STARS.iter().enumerate().map(|(at, value)| {
            let field = field.clone();
            let wanted = (at + 1 != count).then(|| (*value).to_owned());
            let color = if at < count { colors.accent_text } else { colors.line };
            pressable(SharedString::from(format!("star-{}", at + 1)), t_with("properties.stars", at + 1), cx)
                .debug_selector(move || format!("star-{}", at + 1))
                .aria_selected(at + 1 == count)
                .size(px(32.))
                .justify_center()
                .rounded(px(9.))
                .cursor_pointer()
                .child(icon(if at < count { "star-full" } else { "star" }, px(20.)).text_color(color))
                .on_click(cx.listener(move |this, _, _, cx| this.change(field.clone(), wanted.clone(), cx)))
        });
        let different = (now == Value::Different)
            .then(|| div().pl(px(8.)).text_color(colors.muted).child(t("properties.different")));
        line(label, cx).child(div().flex().items_center().children(stars).children(different))
    }
}
