//! The page with what lists do not show: hidden streams, other names, where a link leads, and the checksum.

use std::path::PathBuf;

use backend_core::items::ItemPath;
use backend_engine::inspect::Hood;
use gpui::{
    AnyElement, App, ClipboardItem, Context, IntoElement, Role, SharedString, Stateful, Window, div, prelude::*, px,
};

use super::{
    Properties,
    draw::{fact, line, note},
};
use crate::{
    app::{Backend, Command},
    transfers,
    ui::{
        controls::{quiet, text_button},
        text::{size, t, t_with},
        theme::colors,
    },
};

/// What is known so far. `None` while nobody asked.
#[derive(Default)]
pub struct Under {
    hood: Option<Result<Hood, &'static str>>,
    is_asked: bool,
    sum: Sum,
    /// The stream that is open, with its text. No text means that it is none.
    shown: Option<(PathBuf, Result<Option<String>, &'static str>)>,
}

#[derive(Default)]
enum Sum {
    #[default]
    NotAsked,
    Working,
    Done(String),
    Failed(&'static str),
}

impl Properties {
    /// Call it when the page is opened.
    pub(super) fn read_hood(&mut self, window: &Window, cx: &mut Context<Self>) {
        let (false, [item]) = (self.under.is_asked, self.items.as_slice()) else { return };
        self.under.is_asked = true;
        let reading = Backend::engine(cx).inspect.open(item.clone());
        self.hood_reader = cx.spawn_in(window, async move |this, cx| {
            let read = match reading {
                Ok(reading) => reading.next().await.unwrap_or(Err("failed")),
                Err(_) => Err("failed"),
            };
            // The window may be closed by now, here and below.
            let _ = this.update(cx, |this, cx| {
                this.under.hood = Some(read);
                cx.notify();
            });
        });
    }

    fn show_stream(&mut self, stream: PathBuf, window: &Window, cx: &mut Context<Self>) {
        // Pressing it again closes it.
        if self.under.shown.take().is_some_and(|(open, _)| open == stream) {
            return cx.notify();
        }
        let reading = Backend::engine(cx).inspect.read(stream.clone());
        self.hood_reader = cx.spawn_in(window, async move |this, cx| {
            let read = match reading {
                Ok(reading) => reading.next().await.unwrap_or(Err("failed")),
                Err(_) => Err("failed"),
            };
            let _ = this.update(cx, |this, cx| {
                this.under.shown = Some((stream, read));
                cx.notify();
            });
        });
    }

    fn work_out_sum(&mut self, window: &Window, cx: &mut Context<Self>) {
        let [item] = self.items.as_slice() else { return };
        let working = Backend::engine(cx).inspect.checksums(vec![(0, item.clone())]);
        self.under.sum = Sum::Working;
        self.sum_reader = cx.spawn_in(window, async move |this, cx| {
            let sum = match working {
                Ok(working) => working.next().await.map_or(Err("failed"), |(_, sum)| sum),
                Err(_) => Err("failed"),
            };
            let _ = this.update(cx, |this, cx| {
                this.under.sum = sum.map_or_else(Sum::Failed, Sum::Done);
                cx.notify();
            });
        });
        cx.notify();
    }

    pub(super) fn hood_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let hood = match &self.under.hood {
            None => return note("properties.reading", cx).into_any_element(),
            Some(Err(code)) => return self.problem(code, cx).into_any_element(),
            Some(Ok(hood)) => hood,
        };
        let about = self.facts.as_ref().and_then(|facts| facts.about.as_ref());
        let link = about.and_then(|about| about.link.as_ref()).map(|(_, to)| self.link(to, cx));
        let is_file = about.is_some_and(|about| !about.is_folder);
        let names: Vec<_> = hood.names.iter().enumerate().map(|(at, name)| self.name(at, name, cx)).collect();
        let streams: Vec<_> = hood
            .streams
            .iter()
            .enumerate()
            .map(|(at, stream)| {
                let path = stream.path.clone();
                let open = text_button(("stream-open", at), t("properties.open"), false, cx)
                    .tooltip(t_with("properties.open_this", &stream.name))
                    .debug_selector(move || format!("stream-{at}"))
                    .on_click(cx.listener(move |this, _, window, cx| this.show_stream(path.clone(), window, cx)));
                let text = self.under.shown.as_ref().filter(|(shown, _)| *shown == stream.path);
                let text = text.map(|(_, text)| content(text, cx));
                div()
                    .child(row(("stream", at), stream.name.clone().into(), size(stream.size), cx).child(open))
                    .children(text)
            })
            .collect();
        div()
            .children(link)
            .when(is_file, |page| page.child(self.checksum(cx)))
            .child(title("properties.streams", hood.streams.is_empty(), cx))
            .children(streams)
            .when(is_file, |page| page.child(title("properties.names", hood.names.is_empty(), cx)))
            .children(names)
            .into_any_element()
    }

    fn link(&self, to: &std::path::Path, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        // The link can lead from its own folder.
        let from = self.items.first().and_then(|item| item.parent()).unwrap_or(std::path::Path::new(""));
        let target = from.join(to);
        let shown = to.to_string_lossy().trim_start_matches(r"\\?\").to_owned();
        let go = text_button("link-open", t("properties.show"), false, cx)
            .debug_selector(|| "link-open".into())
            .on_click(cx.listener(move |this, _, window, cx| this.leave(Command::Reveal(target.clone()), window, cx)));
        fact("properties.link", shown, cx).child(go)
    }

    fn name(&self, at: usize, name: &ItemPath, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let target = name.clone();
        let show = text_button(("name-show", at), t("properties.show"), false, cx)
            .tooltip(t_with("properties.show_this", name.display()))
            .debug_selector(move || format!("name-{at}"))
            .on_click(cx.listener(move |this, _, window, cx| this.leave(Command::Reveal(target.clone()), window, cx)));
        row(("name", at), name.display().to_string().into(), String::new(), cx).child(show)
    }

    /// Closes this window and does something in the one behind.
    fn leave(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        self.close(window, cx);
        let run = self.run.clone();
        window.defer(cx, move |window, cx| run(command, window, cx));
    }

    fn checksum(&self, cx: &mut Context<Self>) -> AnyElement {
        const LABEL: &str = "properties.checksum";
        match &self.under.sum {
            Sum::NotAsked => {
                let start = text_button("sum-start", t("properties.checksum.start"), false, cx)
                    .debug_selector(|| "sum-start".into())
                    .on_click(cx.listener(|this, _, window, cx| this.work_out_sum(window, cx)));
                line(LABEL, cx).child(start).into_any_element()
            }
            Sum::Working => fact(LABEL, t("properties.checksum.working"), cx).into_any_element(),
            Sum::Failed(code) => fact(LABEL, transfers::error(code), cx).into_any_element(),
            Sum::Done(sum) => {
                let text = sum.clone();
                let copy = text_button("sum-copy", t("properties.copy"), false, cx)
                    .debug_selector(|| "sum-copy".into())
                    .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(text.clone())));
                fact(LABEL, sum.clone(), cx).child(copy).into_any_element()
            }
        }
    }
}

/// Above a list, or in place of an empty one.
fn title(key: &'static str, is_empty: bool, cx: &App) -> impl IntoElement + use<> {
    let text = if is_empty { format!("{}: {}", t(key), t("properties.nothing")) } else { t(key).to_owned() };
    div()
        .id(key)
        .debug_selector(move || key.into())
        .role(Role::Heading)
        .aria_label(text.clone())
        .pt(px(14.))
        .pb(px(4.))
        .text_color(colors(cx).muted)
        .child(text)
}

fn row(id: (&'static str, usize), name: SharedString, more: String, cx: &App) -> Stateful<gpui::Div> {
    let label = if more.is_empty() { name.to_string() } else { format!("{name}, {more}") };
    div()
        .id(id)
        .role(Role::Label)
        .aria_label(label)
        .flex()
        .items_center()
        .gap(px(12.))
        .min_h(px(42.))
        .child(div().flex_1().min_w_0().truncate().child(name))
        .child(div().text_color(colors(cx).muted).child(more))
}

fn content(text: &Result<Option<String>, &'static str>, cx: &App) -> impl IntoElement + use<> {
    let text: SharedString = match text {
        Ok(Some(text)) => text.clone().into(),
        Ok(None) => t("properties.no_text").into(),
        Err(code) => transfers::error(code).into(),
    };
    div()
        .id("stream-text")
        .debug_selector(|| "stream-text".into())
        .role(Role::Label)
        .aria_label(text.clone())
        .max_h(px(180.))
        .overflow_y_scroll()
        .p(px(12.))
        .rounded(px(9.))
        .bg(quiet(cx))
        .child(text)
}

#[cfg(test)]
impl Under {
    pub fn is_read(&self) -> bool {
        self.hood.is_some()
    }

    pub fn shows_text(&self) -> bool {
        self.shown.is_some()
    }

    pub fn has_sum(&self) -> bool {
        matches!(self.sum, Sum::Done(_))
    }
}
