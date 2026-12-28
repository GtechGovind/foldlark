//! A new window opens where the last one was.

use backend_core::settings::WindowPlace;
use backend_engine::hotkey::Screen;
use gpui::{App, Bounds, Context, DisplayId, Pixels, Point, Size, Window, WindowBounds, point, px, size};

use super::{MainWindow, session};
use crate::app::Backend;

/// So that a second window does not hide the first.
const STEP: f32 = 32.;

/// Follows the window in memory. The disk hears of it when a window closes or the app ends.
pub fn follow(window: &mut Window, cx: &mut Context<MainWindow>) -> [gpui::Subscription; 3] {
    let moved = cx.observe_window_bounds(window, |this, window, cx| {
        let Some(place) = now(window) else { return };
        this.place = Some(place);
        session::changed(cx);
        Backend::engine(cx).settings.try_out(|settings| settings.window = Some(place));
    });
    // Without a thread it is saved with the next change.
    let closed = cx.on_release(|this, cx| {
        session::window_closed(this, cx);
        drop(Backend::engine(cx).settings.change_later(|_| ()));
    });
    // Each step to another folder, each tab, scroll and selection comes by here.
    let anything = cx.observe_self(|_, cx| session::changed(cx));
    [moved, closed, anything]
}

/// Where this window is. `None` while it fills the whole screen.
pub fn now(window: &Window) -> Option<WindowPlace> {
    let (WindowBounds::Windowed(bounds) | WindowBounds::Maximized(bounds)) = window.window_bounds() else {
        return None;
    };
    Some(WindowPlace {
        left: f32::from(bounds.left()).round() as i32,
        top: f32::from(bounds.top()).round() as i32,
        width: f32::from(bounds.size.width).round() as u16,
        height: f32::from(bounds.size.height).round() as u16,
        maximized: window.is_maximized(),
    })
}

/// The place of a window that is brought back, or `None` when its monitor is gone.
pub fn place_of(place: WindowPlace, cx: &App) -> Option<(WindowBounds, Option<DisplayId>)> {
    let corner = point(px(place.left as f32), px(place.top as f32));
    let bounds = Bounds::new(corner, size(px(place.width.into()), px(place.height.into())));
    let display = cx.displays().into_iter().find(|display| display.bounds().contains(&bounds.center()))?;
    let bounds = if place.maximized { WindowBounds::Maximized(bounds) } else { WindowBounds::Windowed(bounds) };
    Some((bounds, Some(display.id())))
}

/// The corner of a new window in the middle of this screen. `None` when it opens there anyway.
pub fn corner_on(screen: Screen, cx: &App) -> Option<Point<Pixels>> {
    if place(None, cx).and_then(|(_, display)| display).is_some_and(|display| u64::from(display) == screen) {
        return None;
    }
    let last = Backend::engine(cx).settings.read(|settings| settings.window);
    let display = cx.displays().into_iter().find(|display| u64::from(display.id()) == screen)?;
    let free = display.visible_bounds();
    let middle = Bounds::centered_at(free.center(), last_size(last));
    // The head of a window that is too large must stay in reach.
    Some(point(middle.left().max(free.left()), middle.top().max(free.top())))
}

fn last_size(last: Option<WindowPlace>) -> Size<Pixels> {
    last.map_or(size(px(1100.), px(720.)), |last| size(px(last.width.into()), px(last.height.into())))
}

/// Where a new window opens, or `None` for a place that Windows chooses.
pub fn place(at: Option<Point<Pixels>>, cx: &App) -> Option<(WindowBounds, Option<DisplayId>)> {
    let last = Backend::engine(cx).settings.read(|settings| settings.window);
    let others = cx.windows().len();
    let corner = match (at, last) {
        (Some(at), _) => at,
        (None, Some(last)) => {
            let step = if others > 0 { STEP } else { 0. };
            point(px(last.left as f32 + step), px(last.top as f32 + step))
        }
        (None, None) => return None,
    };
    let bounds = Bounds::new(corner, last_size(last));
    let display = cx.displays().into_iter().find(|display| display.bounds().contains(&bounds.center()));
    if at.is_none() && display.is_none() {
        // The monitor is gone since.
        return None;
    }
    let is_full = at.is_none() && others == 0 && last.is_some_and(|last| last.maximized);
    let bounds = if is_full { WindowBounds::Maximized(bounds) } else { WindowBounds::Windowed(bounds) };
    Some((bounds, display.map(|display| display.id())))
}
