//! What the headless tests of the list share.

use std::{
    cell::RefCell,
    fs,
    io::ErrorKind,
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

use backend_core::items::{Filter, Item, Show, SortOrder, sort_items};
use backend_engine::{Engine, files::FolderEvent};
use gpui::{AppContext, Entity, Modifiers, TestAppContext, VisualTestContext, point, size};

use super::*;
use crate::ui;
use backend_core::actions::ActionId;

/// A folder of its own for each test, removed afterwards.
pub struct TestFolder(pub PathBuf);

impl TestFolder {
    pub fn new(files: &[&str]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        // Windows gives process ids again, so a test program that was killed can have left one with this name.
        let folder = loop {
            let name = format!("files-view-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
            let folder = std::env::temp_dir().join(name);
            match fs::create_dir(&folder) {
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                made => break made.map(|()| Self(folder)).unwrap(),
            }
        };
        files.iter().for_each(|name| fs::write(folder.0.join(name), "test").unwrap());
        folder
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        // One test removes the folder itself.
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A window with one pane, and menus above it.
struct Host(Entity<FolderView>);

impl Render for Host {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().relative().child(self.0.clone()).child(crate::menus::layer(window, cx))
    }
}

pub struct Test<'a> {
    pub view: Entity<FolderView>,
    /// What the view asked the window for.
    pub asked: Rc<RefCell<Vec<Command>>>,
    pub cx: &'a mut VisualTestContext,
    _data: TestFolder,
}

pub fn item(name: &str) -> Item {
    let is_folder = !name.contains('.');
    Item {
        name: name.into(),
        kind: if is_folder { ItemKind::Folder } else { ItemKind::File },
        size: if is_folder { 0 } else { 10 },
        modified: None,
        hidden: false,
        system: false,
        cloud_only: false,
    }
}

pub fn rows(items: Vec<Item>) -> Rows {
    let sorted = sort_items(&items, SortOrder::default(), &|| false).unwrap();
    let show = Show { hidden: true, system: true };
    let visible = Filter::default().apply(&items, &sorted, show, &|| false).unwrap().visible;
    Rows { items: Arc::new(items), visible, ..Rows::default() }
}

pub fn named(names: &[&str]) -> Rows {
    rows(names.iter().map(|name| item(name)).collect())
}

impl<'a> Test<'a> {
    /// A pane of 800 by 600 that shows `place`.
    pub fn at(place: Place, cx: &'a mut TestAppContext) -> Self {
        // The engine answers from its own threads.
        cx.executor().allow_parking();
        let data = TestFolder::new(&[]);
        let asked = Rc::new(RefCell::new(Vec::new()));
        let run: Run = {
            let asked = asked.clone();
            Rc::new(move |command, _, _| asked.borrow_mut().push(command))
        };
        cx.update(|cx| {
            gpui_component::init(cx);
            ui::theme::apply(
                &backend_core::settings::Settings { theme: backend_core::settings::Theme::Dark, ..Default::default() },
                cx,
            );
            Backend::install(Engine::new(&data.0), cx);
        });
        let (host, cx) = cx.add_window_view(|window, cx| Host(cx.new(|cx| FolderView::new(place, run, window, cx))));
        let view = host.read_with(cx, |host, _| host.0.clone());
        cx.simulate_resize(size(px(800.), px(600.)));
        view.update_in(cx, |view, window, cx| view.focus(window, cx));
        Self { view, asked, cx, _data: data }
    }

    /// A pane with made-up rows, as if the engine had sent them.
    pub fn with(new: Rows, cx: &'a mut TestAppContext) -> Self {
        let mut test = Self::at(Place::Home, cx);
        test.view.update(test.cx, |view, _| view.place = Place::Folder(r"C:\made up".into()));
        test.send(FolderEvent::Rows(new));
        test
    }

    pub fn send(&mut self, event: FolderEvent) {
        self.view.update_in(self.cx, |view, window, cx| view.folder_event(event, window, cx));
        self.cx.run_until_parked();
    }

    /// Waits for work on other threads.
    pub fn until(&mut self, what: &str, is_so: impl Fn(&FolderView) -> bool) {
        let started = Instant::now();
        loop {
            self.cx.run_until_parked();
            if self.view.read_with(self.cx, |view, _| is_so(view)) {
                return;
            }
            assert!(started.elapsed() < Duration::from_secs(5), "waited in vain: {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    pub fn act(&mut self, action: ActionId) {
        self.view.update_in(self.cx, |view, window, cx| assert!(view.action(action, window, cx)));
        self.cx.run_until_parked();
    }

    /// A point on the name of a row.
    pub fn at_row(&mut self, row: usize) -> gpui::Point<gpui::Pixels> {
        self.view.read_with(self.cx, |view, _| {
            let top = view.scroll.0.borrow().base_handle.bounds().origin.y;
            point(px(60.), top + px((row as f32 + 0.5) * view.line_height() - view.scrolled()))
        })
    }

    pub fn click(&mut self, row: usize, keys: Modifiers) {
        let at = self.at_row(row);
        self.cx.simulate_click(at, keys);
    }

    pub fn selected(&mut self) -> Vec<String> {
        let name = |path: ItemPath| path.file_name().unwrap().to_string_lossy().into_owned();
        self.view.read_with(self.cx, |view, _| view.selected().into_iter().map(name).collect())
    }

    pub fn shown(&mut self) -> Vec<String> {
        self.view.read_with(self.cx, |view, _| names(view))
    }
}

pub fn names(view: &FolderView) -> Vec<String> {
    view.rows.visible.iter().map(|&row| view.rows.items[row].name.clone()).collect()
}

pub fn many(count: usize) -> Rows {
    rows((0..count).map(|number| item(&format!("photo {number:06}.jpg"))).collect())
}
