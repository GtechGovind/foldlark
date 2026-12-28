//! Looks for words in a document, and goes from one place to the next.

use std::time::Duration;

use backend_engine::media::{Found, Pages};
use gpui::{Context, Entity, Focusable, IntoElement, Role, Subscription, Task, Window, div, prelude::*, px};
use gpui_component::{
    Disableable,
    input::{Input, InputEvent, InputState},
};

use super::pages::PagesView;
use crate::{
    app::Backend,
    ui::{
        controls::icon_button,
        icons::icon,
        text::{number, t},
        theme::{colors, letters, small_shadow},
    },
};

/// While somebody types, only the last word is looked for.
const PAUSE: Duration = Duration::from_millis(250);

/// The search box on a document, and what it has found.
pub struct Find {
    input: Entity<InputState>,
    pages: Pages,
    /// What is or was looked for.
    words: String,
    /// Each page that has the words, in order.
    found: Vec<Found>,
    /// The one that is looked at: a page in `found`, and one of its places.
    now: Option<(usize, usize)>,
    /// The search began here, so the first place after this is shown first.
    from_page: usize,
    is_searching: bool,
    search: Task<()>,
    _events: [Subscription; 2],
}

/// A line on a page, and which of its letters.
pub type FoundPlace = (usize, (u32, u32, u32));

impl Find {
    pub fn new(pages: Pages, window: &mut Window, cx: &mut Context<PagesView>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(t("preview.find.placeholder")));
        let typed = cx.subscribe_in(&input, window, |view, _, event: &InputEvent, _, cx| match event {
            InputEvent::Change => view.search(cx),
            InputEvent::PressEnter { shift, .. } => view.find_next(!shift, cx),
            InputEvent::Focus | InputEvent::Blur => {}
        });
        let (view, focus) = (cx.weak_entity(), input.read(cx).focus_handle(cx));
        // The text box would keep Escape for itself.
        let escape = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key == "escape" && focus.is_focused(window) {
                cx.stop_propagation();
                // The preview may be closing.
                let _ = view.update(cx, |view, cx| view.close_find(window, cx));
            }
        });
        Self {
            input,
            pages,
            words: String::new(),
            found: Vec::new(),
            now: None,
            from_page: 0,
            is_searching: false,
            search: Task::ready(()),
            _events: [typed, escape],
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<PagesView>) {
        self.input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
    }

    /// Looks for what is in the box now.
    pub fn start(&mut self, from_page: usize, cx: &mut Context<PagesView>) {
        let words = self.input.read(cx).value().trim().to_owned();
        // A space at the end, or Enter, changes nothing.
        if words == self.words {
            return;
        }
        self.words.clone_from(&words);
        (self.found, self.now, self.from_page) = (Vec::new(), None, from_page);
        self.is_searching = !words.is_empty();
        if words.is_empty() {
            self.search = Task::ready(());
            return;
        }
        let pages = self.pages.clone();
        self.search = cx.spawn(async move |view, cx| {
            cx.background_executor().timer(PAUSE).await;
            let Ok(running) = view.update(cx, |_, cx| Backend::engine(cx).media.find(&pages, words)) else { return };
            // Without a thread it ends as if there was nothing.
            if let Ok(running) = running {
                while let Some(found) = running.next().await {
                    if view.update(cx, |view, cx| view.found(Some(found), cx)).is_err() {
                        return;
                    }
                }
            }
            // The preview may be closed by now.
            let _ = view.update(cx, |view, cx| view.found(None, cx));
        });
    }

    /// Takes the places on one more page, or `None` at the end. Returns the place to show now, if it is a new one.
    pub fn add(&mut self, found: Option<Found>) -> Option<FoundPlace> {
        match found {
            Some(found) => self.found.push(found),
            None => self.is_searching = false,
        }
        if self.now.is_some() {
            return None;
        }
        let after = self.found.iter().position(|found| found.page as usize >= self.from_page);
        // Before the search has ended there may still be one behind.
        let first = after.or((!self.is_searching && !self.found.is_empty()).then_some(0))?;
        self.now = Some((first, 0));
        self.here()
    }

    /// The next place, or the one before. After the last one comes the first.
    pub fn step(&mut self, forward: bool) -> Option<FoundPlace> {
        let (page, place) = self.now?;
        let count = self.found.len();
        self.now = Some(if forward {
            if place + 1 < self.found[page].places.len() { (page, place + 1) } else { ((page + 1) % count, 0) }
        } else if place > 0 {
            (page, place - 1)
        } else {
            let page = (page + count - 1) % count;
            (page, self.found[page].places.len().saturating_sub(1))
        });
        self.here()
    }

    fn here(&self) -> Option<FoundPlace> {
        let (page, place) = self.now?;
        let found = self.found.get(page)?;
        Some((found.page as usize, *found.places.get(place)?))
    }

    /// The places on a page, and which of them is looked at.
    pub fn on(&self, page: usize) -> impl Iterator<Item = ((u32, u32, u32), bool)> {
        let at = self.found.binary_search_by_key(&page, |found| found.page as usize).ok();
        let places = at.map_or(&[][..], |at| &self.found[at].places);
        places.iter().enumerate().map(move |(place, found)| (*found, self.now == at.map(|at| (at, place))))
    }

    /// Such as "3 of 12".
    fn hint(&self) -> String {
        let all: usize = self.found.iter().map(|found| found.places.len()).sum();
        match self.now {
            Some((page, place)) => {
                let before: usize = self.found[..page].iter().map(|found| found.places.len()).sum();
                t("preview.done_of").replacen("{}", &number(before + place + 1), 1).replacen("{}", &number(all), 1)
            }
            None if self.is_searching => t("preview.find.searching").into(),
            None if self.words.is_empty() => String::new(),
            None => t("preview.find.nothing").into(),
        }
    }

    pub fn draw(&self, cx: &mut Context<PagesView>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let hint = self.hint();
        let has_none = self.now.is_none();
        let step = |id, name, label, forward| {
            icon_button(id, name, t(label))
                .size(px(30.))
                .disabled(has_none)
                .on_click(cx.listener(move |view, _, _, cx| view.find_next(forward, cx)))
        };
        div()
            .id("preview-find")
            .role(Role::Search)
            .debug_selector(|| "preview-find".into())
            .absolute()
            .top(px(12.))
            .right(px(20.))
            .w(px(340.))
            .max_w_full()
            .h(px(42.))
            .pl(px(12.))
            .pr(px(6.))
            .flex()
            .items_center()
            .gap(px(4.))
            .rounded(px(12.))
            .bg(colors.panel)
            .shadow(small_shadow(cx))
            .child(icon("search", px(18.)).text_color(colors.muted))
            .child(Input::new(&self.input).aria_label(t("preview.find")).appearance(false).flex_1())
            .child(
                div()
                    .id("preview-find-hint")
                    .role(Role::Status)
                    .aria_label(hint.clone())
                    .flex_none()
                    .text_size(letters(13., cx))
                    .text_color(colors.muted)
                    .child(hint),
            )
            .child(step("preview-find-before", "chevron-up", "preview.find.before", false))
            .child(step("preview-find-next", "chevron-down", "preview.find.next", true))
            .child(
                icon_button("preview-find-close", "close", t("preview.find.close"))
                    .size(px(30.))
                    .on_click(cx.listener(|view, _, window, cx| view.close_find(window, cx))),
            )
    }
}

impl PagesView {
    pub fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let find = self.find.take().unwrap_or_else(|| Find::new(self.pages.clone(), window, cx));
        find.focus(window, cx);
        self.find = Some(find);
        cx.notify();
    }

    pub(super) fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.find, self.going) = (None, None);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Looks for the words that are in the box now.
    pub(super) fn search(&mut self, cx: &mut Context<Self>) {
        let page = self.place().0;
        if let Some(find) = &mut self.find {
            find.start(page, cx);
        }
        cx.notify();
    }

    pub(super) fn found(&mut self, found: Option<Found>, cx: &mut Context<Self>) {
        if let Some(place) = self.find.as_mut().and_then(|find| find.add(found)) {
            self.go_to(place);
        }
        cx.notify();
    }

    pub(super) fn find_next(&mut self, forward: bool, cx: &mut Context<Self>) {
        if let Some(place) = self.find.as_mut().and_then(|find| find.step(forward)) {
            self.go_to(place);
        }
        cx.notify();
    }

    fn go_to(&mut self, place: FoundPlace) {
        self.going = Some(place);
        if !self.letters.contains_key(&place.0) {
            // Its letters are read when the page is in sight.
            self.scrolled = self.paper.top(place.0, self.width());
        }
    }

    /// Brings the place that was looked for into the middle, unless it is in sight.
    pub(super) fn arrive(&mut self, cx: &mut Context<Self>) {
        let Some((page, (line, from, _))) = self.going else { return };
        let Some(letters) = self.letters.get(&page) else { return };
        self.going = None;
        let Some(line) = letters.lines.get(line as usize) else { return };
        let (width, height) = self.paper.size(page, self.width());
        let y = self.paper.top(page, self.width()) + f64::from(line.top) * height;
        let screen = f64::from(self.body.height);
        // The box of the search lies above the first lines.
        let sight = self.scrolled + screen * 0.15..self.scrolled + screen * 0.85;
        if !sight.contains(&y) {
            self.scrolled = y - screen / 3.;
        }
        let x = f64::from(line.edges.get(from as usize).copied().unwrap_or(0.5) - 0.5) * width;
        let half = f64::from(self.body.width) / 2.;
        if (x - self.aside).abs() > half * 0.8 {
            self.aside = x;
        }
        self.scroll_by(0., 0., cx);
    }
}
