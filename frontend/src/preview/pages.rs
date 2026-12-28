//! A document or a font: pages below each other. Only the pages on the screen are drawn and kept.

use std::{collections::HashMap, ops::Range, rc::Rc};

use backend_engine::media::Pages;
use gpui::{
    Axis, Context, FocusHandle, Pixels, Point, Role, ScrollEvent, SharedString, Size, Subscription, Task, Window, div,
    img, point, prelude::*, px, relative,
};
use gpui_component::scroll::Scrollbar;

use super::{
    content::page_of,
    fetching::Drawn,
    find::{Find, FoundPlace},
    letters::{Letters, Selection},
    panel::{self, Kind},
    paper::Paper,
    scroll_bar::Bar,
    tools::Zoom,
};
use crate::{
    app::Run,
    ui::{text::t, theme::colors},
};

/// How wide the widest page is at first, if the panel has the room.
const USUAL_WIDTH: f32 = 860.;
const BESIDE: f32 = 24.;
const MIN_ZOOM: f32 = 0.25;
const MAX_ZOOM: f32 = 8.;
const ZOOM_STEP: f32 = 1.25;
/// What a key scrolls, and one line of the mouse wheel.
const STEP: f64 = 60.;
const LINE: Pixels = px(20.);

pub struct PagesView {
    pub(super) pages: Pages,
    pub(super) paper: Paper,
    pub(super) run: Run,
    /// Of the whole preview. A click on a page gives it the keyboard.
    pub(super) focus: FocusHandle,
    pub(super) body: Size<Pixels>,
    zoom: f32,
    /// What is above the panel.
    pub(super) scrolled: f64,
    /// How far the middle of the pages is to the left of the middle of the panel.
    pub(super) aside: f64,
    pub(super) drawn: HashMap<usize, Drawn>,
    /// One page at a time, so that the newest wish never waits behind old ones.
    pub(super) drawing: Option<Task<()>>,
    pub(super) letters: HashMap<usize, Rc<Letters>>,
    pub(super) reading: Option<Task<()>>,
    pub(super) selection: Option<Selection>,
    /// Where the pointer is while it selects.
    pub(super) selecting: Option<Point<Pixels>>,
    pub(super) copying: Option<Task<()>>,
    pub(super) find: Option<Find>,
    /// This place is brought into sight as soon as the letters of its page are here.
    pub(super) going: Option<FoundPlace>,
    beside: Bar,
    below: Bar,
    _released: Subscription,
}

impl PagesView {
    pub fn new(pages: Pages, run: Run, focus: FocusHandle, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // GPUI keeps drawn pictures in graphics memory until it is told.
        let released = cx.on_release(|this, cx| {
            for image in this.drawn.drain().filter_map(|(_, drawn)| drawn.image) {
                cx.drop_image(image, None);
            }
        });
        Self {
            paper: Paper::new(&pages.sizes),
            pages,
            run,
            focus,
            body: panel::body(Kind::Wide, window).size,
            zoom: 1.,
            scrolled: 0.,
            aside: 0.,
            drawn: HashMap::new(),
            drawing: None,
            letters: HashMap::new(),
            reading: None,
            selection: None,
            selecting: None,
            copying: None,
            find: None,
            going: None,
            beside: Bar::new(Axis::Vertical),
            below: Bar::new(Axis::Horizontal),
            _released: released,
        }
    }

    /// How wide the widest page is now.
    pub(super) fn width(&self) -> f64 {
        let room = (f32::from(self.body.width) - 2. * BESIDE).clamp(1., USUAL_WIDTH);
        f64::from(room * self.zoom)
    }

    /// The page in the middle of the panel, from 0, and how many there are.
    pub fn place(&self) -> (usize, usize) {
        let middle = self.scrolled + f64::from(self.body.height) / 2.;
        (self.paper.at(middle, self.width()), self.paper.count())
    }

    pub fn resize(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let old = self.width();
        self.body = panel::body(Kind::Wide, window).size;
        self.scrolled = self.paper.moved(self.scrolled, old, self.width());
        self.scroll_by(0., 0., cx);
    }

    fn middle(&self) -> Point<Pixels> {
        point(self.body.width / 2., self.body.height / 2.)
    }

    /// Zooms so that what is at `at` in the panel stays there.
    fn zoom_to(&mut self, zoom: f32, at: Point<Pixels>, cx: &mut Context<Self>) {
        let old = self.width();
        self.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        // Many small steps would otherwise never meet it again.
        if (self.zoom - 1.).abs() < 0.01 {
            self.zoom = 1.;
        }
        let (x, y) = (f64::from(at.x - self.body.width / 2.), f64::from(at.y));
        self.scrolled = self.paper.moved(self.scrolled + y, old, self.width()) - y;
        self.aside = (self.aside + x) * self.width() / old - x;
        self.scroll_by(0., 0., cx);
    }

    /// How much is out of sight: below, and on each side.
    fn hidden(&self) -> (f64, f64) {
        let wide = self.width() + 2. * f64::from(BESIDE) - f64::from(self.body.width);
        ((self.paper.height(self.width()) - f64::from(self.body.height)).max(0.), (wide / 2.).max(0.))
    }

    pub(super) fn scroll_by(&mut self, x: f64, y: f64, cx: &mut Context<Self>) {
        let (below, beside) = self.hidden();
        self.scrolled = (self.scrolled + y).clamp(0., below);
        self.aside = (self.aside + x).clamp(-beside, beside);
        cx.notify();
    }

    /// Returns whether the key did something here.
    pub fn key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let screen = (f64::from(self.body.height) - STEP).max(STEP);
        match key {
            "+" | "=" => self.zoom_in(window, cx),
            "-" => self.zoom_out(window, cx),
            "0" => self.fit(window, cx),
            "up" => self.scroll_by(0., -STEP, cx),
            "down" => self.scroll_by(0., STEP, cx),
            // With Shift. Alone they go to another file.
            "left" => self.scroll_by(-STEP, 0., cx),
            "right" => self.scroll_by(STEP, 0., cx),
            "pageup" => self.scroll_by(0., -screen, cx),
            "pagedown" => self.scroll_by(0., screen, cx),
            "home" => self.scroll_by(0., f64::NEG_INFINITY, cx),
            "end" => self.scroll_by(0., f64::INFINITY, cx),
            "f3" => self.find_next(!window.modifiers().shift, cx),
            _ => return false,
        }
        true
    }

    /// The same for a key with Ctrl.
    pub fn control(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match key {
            "f" => self.open_find(window, cx),
            "a" => {
                self.selection = Some(Selection::all(self.paper.count()));
                cx.notify();
            }
            "c" if self.has_selection() => self.copy(window, cx),
            _ => return false,
        }
        true
    }

    /// The pages that are at least a little in sight.
    pub(super) fn visible(&self) -> Range<usize> {
        let width = self.width();
        let first = self.paper.at(self.scrolled, width);
        let last = self.paper.at(self.scrolled + f64::from(self.body.height), width);
        first..(last + 1).min(self.paper.count())
    }

    fn wheel(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let by = event.delta.pixel_delta(LINE);
        if event.modifiers.control {
            let at = event.position - panel::body(Kind::Wide, window).origin;
            self.zoom_to(self.zoom * ZOOM_STEP.powf(f32::from(by.y) / f32::from(LINE * 3.)), at, cx);
        } else {
            self.scroll_by(-f64::from(by.x), -f64::from(by.y), cx);
        }
        cx.stop_propagation();
    }

    /// Follows the scroll bars, and tells them where the pages are.
    fn follow_bars(&mut self, window: &Window, cx: &mut Context<Self>) {
        let (below, beside) = self.hidden();
        if let Some(part) = self.beside.take_drag() {
            self.scroll_by(0., f64::from(part) * below - self.scrolled, cx);
        }
        if let Some(part) = self.below.take_drag() {
            self.scroll_by((f64::from(part) * 2. - 1.) * beside - self.aside, 0., cx);
        }
        let view = panel::body(Kind::Wide, window);
        self.beside.set(view, view.size.height + px(below as f32), (self.scrolled / below.max(1.)) as f32);
        let part = (self.aside / beside.max(1.) + 1.) / 2.;
        self.below.set(view, view.size.width + px(2. * beside as f32), part as f32);
    }

    /// The marks on a page: what was found, and what is selected.
    fn marks(&self, page: usize, cx: &Context<Self>) -> Vec<gpui::Div> {
        let (Some(letters), colors) = (self.letters.get(&page), colors(cx)) else { return Vec::new() };
        let mark = |line: usize, part: Range<usize>, color| {
            let line = letters.lines.get(line)?;
            let (left, right) = (*line.edges.get(part.start)?, *line.edges.get(part.end)?);
            let place = div().absolute().left(relative(left)).top(relative(line.top)).bg(color);
            Some(place.w(relative(right - left)).h(relative(line.bottom - line.top)))
        };
        let found = self.find.iter().flat_map(|find| find.on(page)).filter_map(|((line, from, to), is_now)| {
            mark(line as usize, from as usize..to as usize, if is_now { colors.found_now } else { colors.found })
        });
        let selected = self.selection.and_then(|selection| selection.on(page)).into_iter().flat_map(|(from, to)| {
            (0..letters.lines.len()).filter_map(move |line| {
                let part = letters.part(line, from, to);
                (!part.is_empty()).then(|| mark(line, part, colors.marked)).flatten()
            })
        });
        found.chain(selected).collect()
    }

    fn page(&self, page: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (width, height) = self.paper.size(page, self.width());
        let left = f64::from(self.body.width) / 2. - width / 2. - self.aside;
        let top = self.paper.top(page, self.width()) - self.scrolled;
        let drawn = self.drawn.get(&page);
        let name = page_of(page, self.paper.count());
        let spoken = self.letters.get(&page).map_or(SharedString::default(), |letters| letters.spoken.clone());
        let colors = colors(cx);
        div()
            .id(("preview-page", page))
            .role(Role::Article)
            .aria_label(format!("{name}. {spoken}"))
            .absolute()
            .left(px(left as f32))
            .top(px(top as f32))
            .w(px(width as f32))
            .h(px(height as f32))
            .bg(colors.page)
            .children(drawn.and_then(|drawn| drawn.image.clone()).map(|image| img(image).size_full()))
            .when(drawn.is_some_and(|drawn| drawn.image.is_none()), |page| {
                let words = div().text_color(colors.page_edge).child(t("preview.page_problem"));
                page.flex().items_center().justify_center().child(words)
            })
            .children(self.marks(page, cx))
    }
}

impl Zoom for PagesView {
    fn percent(&self) -> u32 {
        (self.zoom * 100.).round() as u32
    }

    fn zoom_in(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.zoom_to(self.zoom * ZOOM_STEP, self.middle(), cx);
    }

    fn zoom_out(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.zoom_to(self.zoom / ZOOM_STEP, self.middle(), cx);
    }

    fn fit(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.zoom_to(1., self.middle(), cx);
    }
}

impl Render for PagesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow_bars(window, cx);
        self.arrive(cx);
        self.fetch(window, cx);
        let pages: Vec<_> = self.visible().map(|page| self.page(page, cx)).collect();
        div()
            .id("preview-pages")
            .debug_selector(|| "preview-pages".into())
            .role(Role::Document)
            .aria_label(t("preview.pages"))
            .relative()
            .size_full()
            .overflow_hidden()
            .on_scroll(cx.listener(Self::wheel))
            .child(self.select_area(window, cx).children(pages))
            .child(div().absolute().inset_0().child(Scrollbar::vertical(&self.beside)))
            .child(div().absolute().inset_0().child(Scrollbar::horizontal(&self.below)))
            .children(self.find.as_ref().map(|find| find.draw(cx)))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/preview/pages.rs"]
pub mod tests;
