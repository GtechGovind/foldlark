//! Looks into the list of all file names: which kinds there are, the largest files and the newest.

use std::time::Duration;

use backend_engine::search::{Explore, Explored, Found, KindShare};
use gpui::{
    AnyElement, App, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Task, div, px, relative,
};

use super::{SettingsView, controls::segments};
use crate::{
    app::{Backend, Command},
    ui::{
        controls::{pressable, quiet},
        motion,
        text::{number, size, t, t_with},
        theme::{colors, letters},
    },
};

/// Until then the user sees nothing new, because the answer is nearly there.
const SOON: Duration = Duration::from_millis(100);
const VIEWS: [(Explore, &str); 3] = [
    (Explore::Kinds, "settings.explore.kinds"),
    (Explore::Largest, "settings.explore.largest"),
    (Explore::Newest, "settings.explore.newest"),
];

#[derive(Default)]
pub struct Explorer {
    view: Option<Explore>,
    list: List,
    looking: Option<Task<()>>,
}

#[derive(Default)]
enum List {
    #[default]
    Nothing,
    /// It takes long enough to say so.
    Waiting,
    Failed,
    Ready(Explored),
}

impl Explorer {
    pub fn is_chosen(&self) -> bool {
        self.view.is_some()
    }

    #[cfg(test)]
    pub fn show(&mut self, explored: Explored) {
        self.list = List::Ready(explored);
    }
}

impl SettingsView {
    pub(super) fn look_into(&mut self, what: Explore, cx: &mut Context<Self>) {
        self.index.explored.view = Some(what);
        let Ok(asked) = Backend::engine(cx).search.explore(what) else {
            self.index.explored.list = List::Failed;
            return cx.notify();
        };
        self.index.explored.looking = Some(cx.spawn(async move |view, cx| {
            use gpui::FutureExt;
            let mut asked = std::pin::pin!(asked.next());
            let first = asked.as_mut().with_timeout(SOON, cx.background_executor()).await;
            let answer = match first {
                Ok(answer) => answer,
                Err(_) => {
                    let _ = view.update(cx, |view, cx| {
                        view.index.explored.list = List::Waiting;
                        cx.notify();
                    });
                    asked.await
                }
            };
            let _ = view.update(cx, |view, cx| {
                view.index.explored.list = match answer {
                    Some(Ok(explored)) => List::Ready(explored),
                    _ => List::Failed,
                };
                view.index.explored.looking = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn explore(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.has_names() {
            return None;
        }
        let view = cx.weak_entity();
        let choose = move |what, _: &mut gpui::Window, cx: &mut App| {
            // The page may be closed by now.
            let _ = view.update(cx, |view, cx| view.look_into(what, cx));
        };
        let views = segments("settings.explore", self.index.explored.view, VIEWS, choose, cx);
        let list = match &self.index.explored.list {
            List::Nothing => div(),
            List::Waiting => waiting(cx),
            List::Failed => note("settings.explore.failed", cx),
            List::Ready(Explored::Kinds(kinds)) if !kinds.is_empty() => shares(kinds, cx),
            List::Ready(Explored::Files(files)) if !files.is_empty() => {
                div().children(files.iter().enumerate().map(|(place, found)| self.found_file(place, found, cx)))
            }
            List::Ready(_) => note("settings.explore.nothing", cx),
        };
        Some(div().child(div().pb(px(8.)).flex().child(views)).child(list).into_any_element())
    }

    fn found_file(&self, place: usize, found: &Found, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let path = found.path.clone();
        let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
        let folder = path.parent().map(|folder| folder.to_string_lossy().into_owned());
        let folder =
            folder.map(|folder| div().truncate().text_size(letters(12.5, cx)).text_color(colors.muted).child(folder));
        pressable(("settings-found", place), t_with("settings.explore.show", path.display()), cx)
            .debug_selector(|| format!("settings-found-{place}"))
            .min_h(px(46.))
            .px(px(8.))
            .gap(px(12.))
            .rounded(px(10.))
            .cursor_pointer()
            .hover(move |style| style.bg(colors.selected))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().font_weight(FontWeight(500.)).child(name))
                    .children(folder),
            )
            .child(small(size(found.item.size), cx))
            .on_click(cx.listener(move |view, _, window, cx| {
                (view.run.clone())(Command::Reveal(path.clone()), window, cx);
            }))
    }
}

/// Each kind of file with its share of all bytes.
fn shares(kinds: &[KindShare], cx: &App) -> Div {
    let all = kinds.iter().map(|kind| kind.bytes).sum::<u64>().max(1);
    div().children(kinds.iter().map(|kind| {
        let name = match kind.ending.as_str() {
            "" => t("settings.explore.no_ending").to_string(),
            ending => ending.to_uppercase(),
        };
        let share = div().h_full().w(relative(kind.bytes as f32 / all as f32)).rounded(px(4.)).bg(colors(cx).accent);
        div()
            .h(px(36.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(div().w(px(90.)).flex_none().truncate().child(name))
            .child(div().flex_1().h(px(8.)).rounded(px(4.)).bg(quiet(cx)).child(share))
            .child(small(files(kind.files as usize), cx))
            .child(small(size(kind.bytes), cx))
    }))
}

fn waiting(cx: &App) -> Div {
    div().children((0..5usize).map(|number| {
        let bar = div().my(px(10.)).h(px(20.)).rounded(px(7.)).bg(quiet(cx));
        motion::waiting(bar, ("settings-waiting", number))
    }))
}

fn note(key: &'static str, cx: &App) -> Div {
    div().py(px(10.)).text_color(colors(cx).muted).child(t(key))
}

/// "1 file", or how many.
pub(super) fn files(count: usize) -> String {
    if count == 1 { t("settings.files.one").into() } else { t_with("settings.files.many", number(count)) }
}

fn small(text: String, cx: &App) -> Div {
    div().flex_none().text_size(letters(13., cx)).text_color(colors(cx).muted).child(text)
}
