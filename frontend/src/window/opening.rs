//! Opens windows and finds the one that should answer.

use backend_core::{
    logs::Job,
    navigation::{Place, Tabs},
    settings::{Blur, OpensIn, Settings, StartIn},
};
use gpui::{
    AnyWindowHandle, App, AppContext, DisplayId, Global, Pixels, Point, Styled, Task, WeakEntity, Window,
    WindowBackgroundAppearance, WindowBounds, WindowOptions, px, size,
};
use gpui_component::{Root, TitleBar};

use super::{MainWindow, going::Missing, remember, session, sidebar::sections::Sections};
use crate::{app::Backend, files::FolderView, transfers};
use backend_core::items::ItemPath;

/// All windows, the one used last at the end.
#[derive(Default)]
struct OpenWindows(Vec<(AnyWindowHandle, WeakEntity<MainWindow>)>);

impl Global for OpenWindows {}

/// Opens a window at `place`. `start` is the start-up job, ended by the first frame.
pub fn open(place: Place, start: Job, cx: &mut App) -> Task<bool> {
    let bounds = remember::place(None, cx);
    open_window(New { tabs: Tabs::new(place), start: Some(start), bounds, is_restored: false, workspace: None }, cx)
}

/// What a new window without a folder shows.
pub fn start_place(cx: &App) -> Place {
    let engine = Backend::engine(cx);
    let downloads = engine.settings.read(|settings| settings.start_in == StartIn::Downloads);
    let folder = if downloads { engine.shell.downloads() } else { None };
    folder.map_or(Place::Home, Place::Folder)
}

/// A window that is to open.
pub(super) struct New {
    pub tabs: Tabs,
    /// The start-up job, ended by the first frame.
    pub start: Option<Job>,
    /// Windows chooses the place without it.
    pub bounds: Option<(WindowBounds, Option<DisplayId>)>,
    /// Its folders were open the last time, so they may be gone.
    pub is_restored: bool,
    /// The workspace that the tabs belong to.
    pub workspace: Option<String>,
}

/// Opens a window around `tabs`, with its corner at `at` on the screen.
pub(super) fn open_tabs(tabs: Tabs, at: Option<Point<Pixels>>, cx: &mut App) {
    let bounds = remember::place(at, cx);
    open_window(New { tabs, start: None, bounds, is_restored: false, workspace: None }, cx).detach();
}

/// Opens a window. The task ends when it is there, with false when Windows did not give one.
pub(super) fn open_window(new: New, cx: &mut App) -> Task<bool> {
    if !new.is_restored {
        session::opens_anew(cx);
    }
    let place = &new.bounds;
    let options = WindowOptions {
        window_background: Backend::engine(cx).settings.read(material),
        window_bounds: place.map(|(bounds, _)| bounds),
        display_id: place.and_then(|(_, display)| display),
        window_min_size: Some(size(px(640.), px(400.))),
        ..TitleBar::window_options()
    };
    let opened = cx.open_window(options, |window, cx| {
        let view = cx.new(|cx| MainWindow::new(new, window, cx));
        let handle = window.window_handle();
        let windows = &mut cx.default_global::<OpenWindows>().0;
        windows.retain(|(_, view)| view.upgrade().is_some());
        windows.push((handle, view.downgrade()));
        // Clear, so that Mica shows where the title bar lets it through.
        cx.new(|cx| Root::new(view, window, cx).bg(gpui::transparent_black()))
    });
    cx.spawn(async move |cx| {
        // The start-up job was dropped, which logs it. Without a window there is nothing to tell the user in.
        let is_open = opened.await.is_ok();
        if !is_open {
            cx.update(|cx| {
                if cx.windows().is_empty() && !transfers::is_working(cx) {
                    cx.quit();
                }
            });
        }
        is_open
    })
}

/// Remembers which window was used last.
pub(super) fn came_to_front(window: &Window, cx: &mut App) {
    let handle = window.window_handle();
    let windows = &mut cx.default_global::<OpenWindows>().0;
    if let Some(at) = windows.iter().position(|(other, _)| *other == handle) {
        let window = windows.remove(at);
        windows.push(window);
    }
}

/// Open windows, the one used last first.
pub(super) fn windows(cx: &App) -> Vec<(AnyWindowHandle, WeakEntity<MainWindow>)> {
    let all = cx.try_global::<OpenWindows>().map(|windows| windows.0.as_slice()).unwrap_or_default();
    all.iter().rev().filter(|(_, view)| view.upgrade().is_some()).cloned().collect()
}

/// Opens the folder of a later start in a new tab of the window used last, or in a window of its own.
pub fn open_from_outside(folder: ItemPath, cx: &mut App) {
    let place = Place::Folder(folder);
    let in_tab = Backend::engine(cx).settings.read(|settings| settings.from_outside == OpensIn::Tab);
    for (handle, view) in windows(cx).into_iter().filter(|_| in_tab) {
        let opened = handle.update(cx, |_, window, cx| {
            view.update(cx, |this, cx| {
                this.tabs.open(place.clone(), true);
                this.show_tab(window, cx);
                this.check_place(Missing::Home, window, cx);
                window.activate_window();
            })
        });
        if opened.is_ok_and(|opened| opened.is_ok()) {
            return;
        }
    }
    open(place, Job::start(backend_core::logs::events::APP), cx).detach();
}

/// Selects this item of the folder that was just opened.
pub fn select_from_outside(item: &ItemPath, cx: &mut App) {
    if let Some((handle, view)) = windows(cx).first().cloned() {
        // A window that is closing has nothing to select.
        let _ = handle.update(cx, |_, window, cx| view.update(cx, |this, cx| this.reveal(item, window, cx)));
    }
}

/// Shows a short message in the window used last. `key` is from `assets/languages`.
pub fn tell(key: &'static str, cx: &mut App) {
    if let Some((handle, view)) = windows(cx).first().cloned() {
        // A window that is closing needs no message.
        let _ = handle.update(cx, |_, window, cx| view.update(cx, |this, cx| this.tell(key, window, cx)));
    }
}

/// Someone changed a setting, here or in the file.
pub fn settings_changed(cx: &mut App) {
    let engine = Backend::engine(cx);
    engine.search.follow(&engine.settings);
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
            this.follow_tree(cx);
            cx.notify();
        });
    }
}
