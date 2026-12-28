//! The lines of the list: titles, results and placeholders.

use std::{ops::Range, path::Path, time::SystemTime};

use backend_core::search::{MatchLine, Words};
use gpui::{
    AnyElement, App, ClickEvent, Context, FontWeight, HighlightStyle, IntoElement, MouseButton, ParentElement, Pixels,
    Role, SharedString, Styled, StyledText, Window, div, prelude::*, px, relative,
};

use super::{
    Palette,
    results::{Choice, Kind, Row},
    words::{marks, reason_key},
};
use crate::{
    app::Backend,
    home::words::when,
    ui::{
        controls::pressable,
        keys,
        motion::waiting,
        text::{number, t, t_with},
        theme::{colors, letters, sizes},
    },
};

pub const TITLE: Pixels = px(37.);
pub const ROW: Pixels = px(44.);
/// With a line of the file below its name.
const TALL: Pixels = px(62.);
/// Narrower lists have no room for the place of a file.
const ROOMY: Pixels = px(620.);

pub fn height(has_line: bool) -> Pixels {
    if has_line { TALL } else { ROW }
}

impl Palette {
    pub fn draw_rows(&self, on_screen: Range<usize>, window: &Window, cx: &Context<Self>) -> Vec<AnyElement> {
        let is_roomy = window.viewport_size().width >= ROOMY;
        let now = SystemTime::now();
        let words = Words::parse(&self.text);
        let typed = words.as_ref().map_or("", Words::text);
        let draw = |at: usize| match self.rows.get(at)? {
            Row::Title(kind, all) => Some(self.draw_title(*kind, *all, cx)),
            Row::Choice(choice) => Some(self.draw_choice(at == self.selected, choice, typed, is_roomy, now, cx)),
            Row::Waiting(at) => Some(draw_waiting(*at, cx)),
        };
        on_screen.filter_map(draw).collect()
    }

    fn draw_title(&self, kind: Kind, all: Option<usize>, cx: &Context<Self>) -> AnyElement {
        let colors = colors(cx);
        let show_all = all.filter(|_| kind != Kind::Commands).map(|all| {
            let label = t_with("search.show_all", number(all));
            pressable(("all", kind as usize), label.clone(), cx)
                .px(px(4.))
                .rounded(px(5.))
                .cursor_pointer()
                .text_color(colors.accent_text)
                .child(label)
                .on_click(cx.listener(move |this, _, window, cx| this.show_only(Some(kind), window, cx)))
        });
        div()
            .w_full()
            .h(TITLE)
            .flex()
            .items_end()
            .justify_between()
            .pl(px(14.))
            .pr(px(10.))
            .pb(px(6.))
            .text_size(px(sizes(cx).text - 1.))
            .font_weight(FontWeight(640.))
            .text_color(colors.muted)
            .child(kind.title())
            .children(show_all)
            .into_any_element()
    }

    fn draw_choice(
        &self,
        is_selected: bool,
        choice: &Choice,
        typed: &str,
        is_roomy: bool,
        now: SystemTime,
        cx: &Context<Self>,
    ) -> AnyElement {
        let colors = colors(cx);
        let mark = HighlightStyle { font_weight: Some(FontWeight(770.)), ..HighlightStyle::default() };
        let name: SharedString = choice.name().to_owned().into();
        let marked = marks(&name, typed).into_iter().map(|part| (part, mark));
        let (about, end): (SharedString, SharedString) = match choice {
            Choice::Command(action, needs) => (
                needs.map(|needs| t(reason_key(needs)).into()).unwrap_or_default(),
                keys::text_of(action.id, cx).unwrap_or_default().into(),
            ),
            Choice::Own(_, needs) => {
                (needs.map_or(choice.kind_name(), |needs| t(reason_key(needs))).into(), SharedString::default())
            }
            Choice::File(found) => {
                let offset = Backend::engine(cx).files.clock_offset();
                let is_file = found.item.kind == backend_core::items::ItemKind::File;
                (
                    place_of(&found.path),
                    found
                        .item
                        .modified
                        .filter(|_| is_file)
                        .map(|time| when(Some(time), now, offset))
                        .unwrap_or_default(),
                )
            }
            Choice::App(_) | Choice::Page(_) | Choice::List(_) | Choice::Workspace(_) => {
                (choice.kind_name().into(), SharedString::default())
            }
            Choice::Words(_) => Default::default(),
        };
        // The whole path is more than there is room for.
        let whole: Option<SharedString> = match choice {
            Choice::File(found) => found.path.parent().map(|folder| folder.to_string_lossy().into_owned().into()),
            _ => (!about.is_empty()).then(|| about.clone()),
        };
        let line = self.line_in(choice);
        let whole = match line {
            Some(line) => Some([whole.unwrap_or_default(), line_text(line).0].join(", ").into()),
            None => whole,
        };
        let is_command = matches!(choice, Choice::Command(..));
        let (clicked, pointed, is_blocked) = (choice.clone(), choice.clone(), choice.is_blocked());
        let quiet = if is_selected { colors.text } else { colors.muted };
        div()
            // Not its place in the list: results may move while the mouse button is down.
            .id(choice.key())
            .role(Role::ListBoxOption)
            .aria_label(name.clone())
            .aria_selected(is_selected)
            .when_some(whole, |row, whole| row.aria_description(whole))
            .when(is_command && !end.is_empty(), |row| row.aria_keyshortcuts(end.clone()))
            .w_full()
            .h(height(line.is_some()))
            .flex()
            .items_center()
            .gap(px(14.))
            .px(px(14.))
            .rounded(px(12.))
            .when(is_selected, |row| row.bg(colors.selected))
            .when(!is_selected, |row| row.hover(move |row| row.bg(colors.raised)))
            // As in a folder, a file has to be selected before a click opens it.
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                let reveal = event.modifiers().control;
                let is_open = is_selected || reveal || !matches!(clicked, Choice::File(_));
                match is_open {
                    true => this.choose(clicked.clone(), reveal, window, cx),
                    false => this.select(&clicked, cx),
                }
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, _, _, cx| this.select(&pointed, cx)))
            .child(self.picture_of(choice, px(28.), cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(sizes(cx).text + 1.))
                            .when(is_blocked, |name| name.text_color(colors.muted))
                            .child(StyledText::new(name).with_highlights(marked)),
                    )
                    .children(line.map(|line| {
                        let (text, marks) = line_text(line);
                        let mark = HighlightStyle { color: Some(colors.text.into()), ..mark };
                        let marked = marks.into_iter().map(|part| (part, mark));
                        div().truncate().text_color(quiet).child(StyledText::new(text).with_highlights(marked))
                    })),
            )
            .when(is_roomy && !about.is_empty(), |row| {
                row.child(div().w(letters(136., cx)).flex_none().truncate().text_color(quiet).child(about))
            })
            .when(!end.is_empty() || !is_command, |row| {
                row.child(div().min_w(px(78.)).flex_none().text_right().text_color(quiet).child(end))
            })
            .into_any_element()
    }
}

/// Such as "12: the line itself", and the parts that match.
fn line_text(line: &MatchLine) -> (SharedString, Vec<Range<usize>>) {
    let start = line.number.map(|number| format!("{number}: ")).unwrap_or_default();
    let marks = line.marks.iter().map(|(from, to)| start.len() + from..start.len() + to).collect();
    (format!("{start}{}", line.text).into(), marks)
}

/// Soft shapes where a result will be.
fn draw_waiting(at: usize, cx: &App) -> AnyElement {
    let line = colors(cx).line;
    let name = [0.46, 0.3, 0.38, 0.55][at % 4];
    let row = div()
        .debug_selector(|| "search-waiting".into())
        .w_full()
        .h(ROW)
        .flex()
        .items_center()
        .gap(px(14.))
        .px(px(14.))
        .child(div().w(px(28.)).h(px(26.)).flex_none().rounded(px(7.)).bg(line))
        .child(div().flex_1().child(div().w(relative(name)).h(px(11.)).rounded(px(6.)).bg(line)))
        .child(div().w(px(90.)).h(px(11.)).flex_none().rounded(px(6.)).bg(line));
    waiting(row, ("waiting", at)).into_any_element()
}

/// The folder a file is in, by its own name.
fn place_of(path: &Path) -> SharedString {
    path.parent().map(crate::home::words::name).unwrap_or_default()
}
