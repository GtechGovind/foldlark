//! What the headless tests share: the panel with the real engine, and a fresh folder with real files.

use std::{
    cell::RefCell,
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
    time::Instant,
};

use backend_engine::Engine;
use gpui::{
    Entity, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, TestAppContext, VisualTestContext, prelude::*, px, size,
};
use gpui_component::Root;

use super::*;
use crate::{app::Command, ui};

pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("transfers-view-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(name);
        // Left by an earlier run with the same process id, whose database was still open.
        let _ = fs::remove_dir_all(&root);
        fs::create_dir(&root).unwrap();
        let long = fs::canonicalize(&root).unwrap();
        Self(PathBuf::from(long.to_str().unwrap().trim_start_matches(r"\\?\")))
    }

    pub fn file(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    pub fn folder(&self, name: &str) -> PathBuf {
        fs::create_dir_all(self.0.join(name)).unwrap();
        self.0.join(name)
    }

    pub fn read(&self, name: &str) -> String {
        match fs::read_to_string(self.0.join(name)) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => "nothing".into(),
            text => text.unwrap_or_else(|error| format!("cannot read it: {error}")),
        }
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // The engine may still close its database.
        for _ in 0..100 {
            if fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

struct Host(Entity<Transfers>);

impl gpui::Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let card = self.0.read(cx).card(cx);
        gpui::div().size_full().relative().child(gpui::div().w(px(196.)).children(card)).child(self.0.clone())
    }
}

pub struct Test<'a> {
    pub view: Entity<Transfers>,
    /// What the view asked the window for.
    pub asked: Rc<RefCell<Vec<Command>>>,
    pub cx: &'a mut VisualTestContext,
}

impl<'a> Test<'a> {
    pub fn new(place: &Folder, cx: &'a mut TestAppContext) -> Self {
        // The engine answers from its own threads.
        cx.executor().allow_parking();
        cx.update(|cx| {
            gpui_component::init(cx);
            cx.set_reduce_motion(true);
            ui::theme::apply(
                &backend_core::settings::Settings { theme: backend_core::settings::Theme::Dark, ..Default::default() },
                cx,
            );
            Backend::install(Engine::new(&place.folder("data")), cx);
            // Later starts can open a window, as in the running app.
            cx.on_window_closed(|cx, _| _ = window_closed(true, cx)).detach();
        });
        Self::window(cx)
    }

    /// A window of its own, in the same app.
    pub fn window(cx: &'a mut TestAppContext) -> Self {
        let asked = Rc::new(RefCell::new(Vec::new()));
        let run: Run = {
            let asked = asked.clone();
            Rc::new(move |command, _, _| asked.borrow_mut().push(command))
        };
        let mut view = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let transfers = cx.new(|cx| Transfers::new(run, window, cx));
            view = Some(transfers.clone());
            let host = cx.new(|_| Host(transfers));
            Root::new(host, window, cx)
        });
        cx.simulate_resize(size(px(1200.), px(800.)));
        cx.simulate_accessibility_activation();
        Self { view: view.unwrap(), asked, cx }
    }

    pub fn start(&mut self, work: FileWork) {
        self.view.update_in(self.cx, |view, window, cx| view.start(work, window, cx));
    }

    /// Waits for work on other threads, and draws the window.
    pub fn until(&mut self, what: &str, is_so: impl Fn(&Transfers) -> bool) {
        self.wait(what, is_so);
        self.draw();
    }

    /// The same, also when the window is closed.
    pub fn wait(&mut self, what: &str, is_so: impl Fn(&Transfers) -> bool) {
        let started = Instant::now();
        loop {
            self.cx.run_until_parked();
            if self.view.read_with(self.cx, |view, _| is_so(view)) {
                return;
            }
            // Windows sometimes holds a delete or rename back for 30 to 90 seconds.
            assert!(started.elapsed() < Duration::from_secs(200), "waited in vain: {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    pub fn ended(&mut self) {
        // With the new history, which moves what is in the panel.
        self.until("everything ends", |view| view.running() == 0 && view.history.reader.is_none());
    }

    pub fn draw(&mut self) {
        self.cx.update(|window, cx| window.draw(cx).clear(cx));
        self.cx.run_until_parked();
        self.cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    pub fn shows(&mut self, name: &'static str) -> bool {
        self.draw();
        self.cx.debug_bounds(name).is_some()
    }

    pub fn click(&mut self, name: &'static str) {
        self.draw();
        let at = self.cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not there")).center();
        self.cx.simulate_click(at, Modifiers::default());
        self.draw();
    }

    /// Presses a key and lets it go, as a hand does. Buttons act on the second half.
    pub fn press(&mut self, key: &'static str) {
        let keystroke = Keystroke::parse(key).unwrap();
        self.cx.simulate_event(KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        self.cx.simulate_event(KeyUpEvent { keystroke });
        self.draw();
    }

    /// The names of all elements with one of these roles.
    pub fn names_of(&mut self, roles: &[&str]) -> Vec<String> {
        let tree: serde_json::Value = serde_json::from_str(&self.heard()).unwrap();
        let nodes = tree["nodes"].as_object().unwrap().values().map(|node| &node["aria"]);
        let named = nodes.filter(|node| roles.contains(&node["role"].as_str().unwrap_or_default()));
        named.filter_map(|node| node["label"].as_str()).map(str::to_owned).collect()
    }

    /// Everything a screen reader hears.
    pub fn heard(&mut self) -> String {
        self.draw();
        self.cx.update(|window, _| window.debug_a11y_tree_json()).unwrap()
    }
}

impl Drop for Test<'_> {
    fn drop(&mut self) {
        // Running work and the engine hold the database open, and the folder is removed next.
        self.view.update(self.cx, |view, _| view.works.clear());
        self.cx.run_until_parked();
        self.cx.cx.update(|cx| Backend::install(Engine::new(Path::new("")), cx));
    }
}
