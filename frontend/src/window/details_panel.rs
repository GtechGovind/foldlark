//! How the panel beside the files looks.

use std::time::SystemTime;

use backend_core::{
    actions::ActionId,
    items::{Item, ItemKind, day_of},
};
use backend_engine::drives::Permissions;
use gpui::{
    AnimationExt, AnyElement, Context, Div, FontWeight, IntoElement, ObjectFit, ParentElement, Role, SharedString,
    Stateful, Styled, StyledImage, Window, div, img, prelude::*, px, relative,
};

use super::{
    MainWindow,
    details::{Inside, is_empty_yet},
    details_sum::lines as together,
};
use crate::{
    app::Backend,
    files::{
        kind_icon,
        words::{Kind, clock, short_day, size_of, type_of},
    },
    tools,
    ui::{
        controls::pressable,
        icons, motion,
        text::{number, size, t, t_with},
        theme::{MONO, colors, letters, shadow, sizes},
    },
};

const WIDTH: f32 = 286.;
const PADDING: f32 = 16.;
/// How high a picture is, and how high a page.
const PICTURE: f32 = 164.;
const PAPER: f32 = 280.;

impl MainWindow {
    pub(super) fn details_panel(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.details_fit(window, cx) {
            return None;
        }
        let folder = self.active_pane()?.shown_folder()?.read(cx);
        let facts = folder.facts();
        let colors = colors(cx);
        let panel = div()
            .id("details")
            .role(Role::Complementary)
            .aria_label(t("window.details"))
            .w(px(WIDTH))
            .flex_none()
            .mr(px(14.))
            .mb(px(14.))
            .rounded(px(14.))
            .flex()
            .flex_col()
            .bg(colors.background)
            .text_size(px(sizes(cx).text))
            .line_height(relative(1.35));
        let inside = div()
            .id("details-inside")
            .flex_1()
            .min_h_0()
            .p(px(PADDING))
            .flex()
            .flex_col()
            .gap(px(PADDING))
            .overflow_y_scroll();
        if is_empty_yet(facts) {
            let inside = inside.when(self.details.is_slow, |inside| inside.child(waiting_page(cx)));
            return Some(panel.child(inside).into_any_element());
        }
        let Some((path, item)) = folder.only_selected() else {
            let (name, lines) = if facts.selected > 1 {
                let mut lines = together(&self.together.added, false);
                // Folders may have no size, so nothing is better than "0 bytes".
                if lines.is_empty() && facts.selected_size > 0 {
                    lines.push(("window.details.size", size(facts.selected_size)));
                }
                (t_with("window.selected", number(facts.selected)), lines)
            } else {
                let place = &self.active_panes()?.active().current().place;
                let items = (!facts.is_failed).then(|| ("window.details.items", number(facts.shown)));
                (self.place_name(place, cx), items.into_iter().collect())
            };
            let sign = frame(PICTURE).child(icons::folder(px(76.), cx));
            return Some(panel.child(inside.child(sign).child(self.facts(name, lines, cx))).into_any_element());
        };
        let offset = Backend::engine(cx).files.clock_offset();
        let now = SystemTime::now();
        let picture = self.details.picture;
        let rights = self.details.rights.as_ref();
        let mut lines = vec![
            ("window.details.type", type_of(&item)),
            (
                "window.details.target",
                self.details.target.as_ref().map(|it| it.display().to_string()).unwrap_or_default(),
            ),
            ("window.details.size", size_of(&item, folder.total_of_selected())),
            ("window.details.pixels", picture.map(|it| format!("{} x {}", it.width, it.height)).unwrap_or_default()),
            match picture.and_then(|picture| picture.taken) {
                Some(taken) => ("window.details.taken", when(taken, now, offset)),
                None => {
                    ("window.details.changed", item.modified.map(|date| when(date, now, offset)).unwrap_or_default())
                }
            },
            ("window.details.rights", rights.map(|rights| mode_words(rights.mode)).unwrap_or_default()),
            ("window.details.owner", rights.map(owner_words).unwrap_or_default()),
        ];
        // Until the first number comes, the index may know the size.
        let sums = together(&self.together.added, true);
        if item.kind == ItemKind::Folder && !sums.is_empty() {
            let at = lines.iter().position(|(label, _)| *label == "window.details.size").unwrap_or_default();
            lines.splice(at..=at, sums);
        }
        let inside = inside
            .child(self.look(&item, cx))
            .child(self.facts(item.name.clone(), lines, cx))
            .children(tools::about(&path, self.run.clone(), cx));
        let to_target = self.details.target.is_some().then_some(("forward", "window.link.go", ActionId::GoToTarget));
        let preview = (item.kind == ItemKind::File).then_some(("eye", "action.preview", ActionId::Preview));
        // They stay in sight while the rest scrolls.
        let buttons = [to_target, preview].into_iter().flatten().map(|(sign, label, action)| {
            div().flex_none().px(px(PADDING)).pb(px(PADDING)).child(wide_button(sign, t(label), action, cx))
        });
        Some(panel.child(inside).children(buttons.collect::<Vec<_>>()).into_any_element())
    }

    /// The picture or the page, or a sign of the file.
    fn look(&self, item: &Item, cx: &Context<Self>) -> AnyElement {
        let (colors, kind) = (colors(cx), Kind::of(item));
        let is_page = match self.details.inside {
            Inside::Image(_) => false,
            Inside::Text(..) => true,
            // The same height as what will probably come, so that nothing jumps.
            _ => matches!(kind, Kind::Document | Kind::Text | Kind::Slides | Kind::Sheet | Kind::Pdf | Kind::Code),
        };
        let frame = frame(if is_page { PAPER } else { PICTURE });
        let paper = |frame: Div| frame.bg(colors.page).shadow(shadow(false, cx));
        let inside = match &self.details.inside {
            Inside::Reading if self.details.is_slow => {
                return motion::waiting(frame.bg(colors.line), "waiting").into_any_element();
            }
            Inside::Reading => return frame.into_any_element(),
            Inside::Closed if item.kind == ItemKind::Folder => {
                return frame.child(icons::folder(px(76.), cx)).into_any_element();
            }
            Inside::Closed => {
                let sign = kind_icon(kind, 76., cx);
                return if is_page { paper(frame) } else { frame }.child(sign).into_any_element();
            }
            Inside::Image(image) => {
                let size = image.size(0);
                // A small one, such as an icon, would only get blurred.
                let fills =
                    i32::from(size.width) as f32 >= WIDTH - 2. * PADDING && i32::from(size.height) as f32 >= PICTURE;
                frame.child(img(image.clone()).size_full().rounded(px(10.)).object_fit(if fills {
                    ObjectFit::Cover
                } else {
                    ObjectFit::ScaleDown
                }))
            }
            Inside::Text(title, rows) => paper(frame).child(
                div()
                    .size_full()
                    .p(px(22.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .overflow_hidden()
                    // Paper is white in the dark as well.
                    .text_color(if colors.dark { colors.on_accent } else { colors.text })
                    .children(title.clone().map(|title| {
                        div()
                            .flex_none()
                            .text_size(letters(16., cx))
                            .line_height(relative(1.25))
                            .font_weight(FontWeight(700.))
                            .child(title)
                    }))
                    .child(
                        div()
                            .whitespace_nowrap()
                            .text_size(letters(11., cx))
                            .line_height(px(16.))
                            .when(title.is_none(), |rows| rows.font_family(MONO))
                            .child(rows.clone()),
                    ),
            ),
        };
        let of = self.details.of.as_ref().map(|(path, _)| path.to_string_lossy().into_owned()).unwrap_or_default();
        let fade = motion::once(motion::LONGEST, cx);
        inside.with_animation(SharedString::from(of), fade, |frame, done| frame.opacity(done)).into_any_element()
    }

    /// The name and what is known, in two columns.
    fn facts(&self, name: String, lines: Vec<(&'static str, String)>, cx: &Context<Self>) -> Stateful<Div> {
        let muted = colors(cx).muted;
        let lines: Vec<_> = lines.into_iter().filter(|(_, fact)| !fact.is_empty()).collect();
        let spoken = lines.iter().fold(name.clone(), |all, (label, fact)| format!("{all}, {} {fact}", t(label)));
        let rows = lines.into_iter().map(|(label, fact)| {
            div()
                .flex()
                .child(div().w(px(sizes(cx).text * 6.)).flex_none().text_color(muted).child(t(label)))
                .child(div().flex_1().min_w_0().font_weight(FontWeight(520.)).child(fact))
        });
        div()
            .id("facts")
            .role(Role::Group)
            // A screen reader hears only names, not the texts inside.
            .aria_label(spoken)
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(PADDING))
            .child(
                div().text_size(letters(16., cx)).line_height(relative(1.3)).font_weight(FontWeight(660.)).child(name),
            )
            .child(div().flex().flex_col().gap(px(9.)).children(rows))
    }
}

fn frame(height: f32) -> Div {
    div().h(px(height)).flex_none().rounded(px(10.)).flex().items_center().justify_center()
}

fn waiting_page(cx: &Context<MainWindow>) -> impl IntoElement + use<> {
    let color = colors(cx).line;
    let bar = |part, height| div().w(relative(part)).h(px(height)).flex_none().rounded(px(6.)).bg(color);
    let bars = div()
        .flex()
        .flex_col()
        .gap(px(PADDING))
        .child(frame(200.).bg(color))
        // Where the name will be.
        .child(div().h(px(PADDING)))
        .children([(0.7, 13.), (0.5, 11.), (0.6, 11.)].map(|(part, height)| bar(part, height)));
    motion::waiting(bars, "waiting")
}

fn wide_button(
    sign: &'static str,
    label: &'static str,
    action: ActionId,
    cx: &Context<MainWindow>,
) -> impl IntoElement + use<> {
    let colors = colors(cx);
    pressable(label, label, cx)
        .h(px(38.))
        .flex_none()
        .justify_center()
        .gap(px(8.))
        .rounded(px(11.))
        .cursor_pointer()
        .bg(colors.behind[1])
        .hover(|button| button.bg(colors.line))
        .font_weight(FontWeight(620.))
        .child(icons::icon(sign, px(18.)).text_color(colors.text))
        .child(label)
        .on_click(cx.listener(move |this, _, window, cx| this.run_action(action, window, cx)))
}

/// As every tool for Linux writes it, such as "rwxr-xr--": for the owner, the group and everybody else.
fn mode_words(mode: u32) -> String {
    let letter = |at: u32| if mode & (1 << (8 - at)) == 0 { '-' } else { ['r', 'w', 'x'][at as usize % 3] };
    (0..9).map(letter).collect()
}

/// Such as "anna, users". Not every server says it.
fn owner_words(rights: &Permissions) -> String {
    [&rights.owner, &rights.group].into_iter().flatten().map(String::as_str).collect::<Vec<_>>().join(", ")
}

/// Such as "Today, 18:22" or "2 Dec, 09:15". `offset` is what the user's clock adds to world time, in seconds.
pub fn when(date: SystemTime, now: SystemTime, offset: i64) -> String {
    let (day, today) = (day_of(date, offset), day_of(now, offset));
    let name = match today - day {
        0 => t("window.details.today").into(),
        1 => t("window.details.yesterday").into(),
        _ => short_day(day, today),
    };
    format!("{name}, {}", clock(date, offset))
}

#[cfg(test)]
#[path = "../../tests/unit/window/details_panel.rs"]
mod tests;
