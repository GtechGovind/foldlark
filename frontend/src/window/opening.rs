//! Opens windows and finds the one that should answer.

use backend_core::{
    items::ItemPath,
    logs::{Job, events},
    navigation::{Place, Side, Tabs},
    settings::{Blur, Settings, StartIn},
};
use backend_engine::hotkey::Screen;
use gpui::{
    AnyWindowHandle, App, AppContext, Context, Global, Pixels, Point, Styled, WeakEntity, Window,
    WindowBackgroundAppearance, WindowOptions, px, size,
};
use gpui_component::{Root, TitleBar};

use super::{MainWindow, remember, sidebar::sections::Sections};
use crate::{app::Backend, files::FolderView, sharing, transfers};

/// All windows, the one used last at the end.
#[derive(Default)]
struct OpenWindows {
    open: Vec<(AnyWindowHandle, WeakEntity<MainWindow>)>,
    /// Asked for, but not there yet.
    coming: usize,
}

impl Global for OpenWindows {}

/// Opens a window at `place`. `start` is the start-up job, ended by the first frame.
pub fn open(place: Place, start: Job, cx: &mut App) {
    open_tabs(Tabs::new(place), Some(start), None, cx);
}

/// Whether a window was asked for that is not there yet.
pub(super) fn is_coming(cx: &App) -> bool {
    cx.try_global::<OpenWindows>().is_some_and(|windows| windows.coming > 0)
}

/// Opens a window without a folder on this screen, unless one came meanwhile.
pub fn open_on(screen: Screen, cx: &mut App) {
    if is_coming(cx) || !cx.windows().is_empty() {
        return;
    }
    let at = remember::corner_on(screen, cx);
    open_tabs(Tabs::new(start_place(cx)), Some(Job::start(events::APP)), at, cx);
}

/// What a new window without a folder shows.
pub fn start_place(cx: &App) -> Place {
    let downloads = Backend::engine(cx).settings.read(|settings| settings.start_in == StartIn::Downloads);
    if downloads { without_home(cx) } else { home(cx) }
}

/// The Home page, or the place that stands in for it when the user has switched it off.
pub(super) fn home(cx: &App) -> Place {
    if Backend::engine(cx).settings.read(|settings| settings.show_home) { Place::Home } else { without_home(cx) }
}

fn without_home(cx: &App) -> Place {
    // Every user has this folder. Without it Home is all that is left.
    Backend::engine(cx).shell.downloads().map_or(Place::Home, Place::Folder)
}

/// Opens a window around `tabs`, with its corner at `at` on the screen.
pub(super) fn open_tabs(tabs: Tabs, start: Option<Job>, at: Option<Point<Pixels>>, cx: &mut App) {
    open_with(tabs, start, at, None, cx);
}

/// Like [`open_tabs`], and selects `item`. The window comes later, so nobody else could do that yet.
pub(super) fn open_with(
    tabs: Tabs,
    start: Option<Job>,
    at: Option<Point<Pixels>>,
    item: Option<ItemPath>,
    cx: &mut App,
) {
    let place = remember::place(at, cx);
    let options = WindowOptions {
        window_background: Backend::engine(cx).settings.read(material),
        window_bounds: place.map(|(bounds, _)| bounds),
        display_id: place.and_then(|(_, display)| display),
        window_min_size: Some(size(px(640.), px(400.))),
        ..TitleBar::window_options()
    };
    let opened = cx.open_window(options, |window, cx| {
        let view = cx.new(|cx| MainWindow::new(tabs, start, window, cx));
        let handle = window.window_handle();
        if let Some(item) = item {
            view.update(cx, |this, cx| this.reveal(&item, window, cx));
        }
        let windows = &mut cx.default_global::<OpenWindows>().open;
        windows.retain(|(_, view)| view.upgrade().is_some());
        windows.push((handle, view.downgrade()));
        // Clear, so that Mica shows where the title bar lets it through.
        cx.new(|cx| Root::new(view, window, cx).bg(gpui::transparent_black()))
    });
    cx.default_global::<OpenWindows>().coming += 1;
    cx.spawn(async move |cx| {
        // The start-up job was dropped, which logs it. Without a window there is nothing to tell the user in.
        let failed = opened.await.is_err();
        cx.update(|cx| {
            cx.default_global::<OpenWindows>().coming -= 1;
            if failed && cx.windows().is_empty() && !transfers::is_working(cx) && !sharing::is_working(cx) {
                cx.quit();
            }
        });
    })
    .detach();
}

/// Remembers which window was used last.
pub(super) fn came_to_front(window: &Window, cx: &mut Context<MainWindow>) {
    let handle = window.window_handle();
    let windows = &mut cx.default_global::<OpenWindows>().open;
    if let Some(at) = windows.iter().position(|(other, _)| *other == handle) {
        let window = windows.remove(at);
        windows.push(window);
    }
}

/// Open windows, the one used last first.
pub(super) fn windows(cx: &App) -> Vec<(AnyWindowHandle, WeakEntity<MainWindow>)> {
    let all = cx.try_global::<OpenWindows>().map(|windows| windows.open.as_slice()).unwrap_or_default();
    all.iter().rev().filter(|(_, view)| view.upgrade().is_some()).cloned().collect()
}

/// Shows a short message in the window used last. `key` is from `assets/languages`.
pub fn tell(key: &'static str, cx: &mut App) {
    if let Some((handle, view)) = windows(cx).first().cloned() {
        // A window that is closing needs no message.
        let _ = handle.update(cx, |_, window, cx| view.update(cx, |this, cx| this.tell(key, window, cx)));
    }
}

impl MainWindow {
    /// Empty text boxes say what they are for. They keep that text, so a new language has to be given to them.
    fn name_boxes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.address.name_box(window, cx);
        self.palette.update(cx, |palette, cx| palette.name_box(window, cx));
        for folder in self.panes.values().filter_map(|pane| pane.folder.as_ref()) {
            folder.update(cx, |folder, cx| folder.name_filter(window, cx));
        }
    }

    /// When Home has been switched off, no tab stays there.
    fn leave_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let place = home(cx);
        if place == Place::Home {
            return;
        }
        let tabs: Vec<_> = self.tabs.all().iter().map(|tab| tab.id()).collect();
        for key in tabs.into_iter().flat_map(|id| [(id, Side::Left), (id, Side::Right)]) {
            let history = self.tabs.get_mut(key.0).and_then(|tab| tab.panes.side_mut(key.1));
            let Some(history) = history.filter(|history| history.current().place == Place::Home) else { continue };
            history.replace(place.clone());
            // A tab that was not opened yet stays closed.
            if self.panes.contains_key(&key) {
                self.show_place(key, window, cx);
            }
            cx.notify();
        }
    }
}

/// Does something in the window used last, if there is one.
pub fn in_front(work: impl FnOnce(&mut Window, &mut App), cx: &mut App) {
    if let Some((handle, _)) = windows(cx).first().cloned() {
        // A window that is closing shows nothing more.
        let _ = handle.update(cx, |_, window, cx| work(window, cx));
    }
}

/// Someone changed a setting, here or in the file.
pub fn settings_changed(cx: &mut App) {
    let engine = Backend::engine(cx);
    engine.search.follow(&engine.settings);
    sharing::follow(cx);
    let (sections, material) =
        Backend::engine(cx).settings.read(|settings| (Sections::read(settings), material(settings)));
    show_sections(&sections, cx);
    for (handle, view) in windows(cx) {
        // A window that is closing needs no new look.
        let _ = handle.update(cx, |_, window, cx| {
            window.set_background_appearance(material);
            let _ = view.update(cx, |this, cx| {
                for folder in this.panes.values().filter_map(|pane| pane.folder.as_ref()) {
                    folder.update(cx, FolderView::settings_changed);
                }
                this.leave_home(window, cx);
                this.name_boxes(window, cx);
                this.details_follow(window, cx);
            });
        });
    }
}

/// What Windows draws behind our glass.
fn material(settings: &Settings) -> WindowBackgroundAppearance {
    match settings.blur {
        // The colour of the frame covers it.
        Blur::Off | Blur::High => WindowBackgroundAppearance::MicaBackdrop,
        Blur::Medium => WindowBackgroundAppearance::MicaAltBackdrop,
        Blur::Low => WindowBackgroundAppearance::Blurred,
    }
}

/// The sidebar is the same in every window.
pub(super) fn show_sections(sections: &Sections, cx: &mut App) {
    for (_, view) in windows(cx) {
        let _ = view.update(cx, |this, cx| {
            this.sidebar.sections = sections.clone();
            cx.notify();
        });
    }
}
