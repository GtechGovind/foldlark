//! What the headless tests share: the panel in a window, with the real engine and without the plugin.

use std::{
    cell::RefCell,
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

use backend_core::settings::{Settings, Theme};
use backend_engine::Engine;
use gpui::{Keystroke, Modifiers, TestAppContext, VisualTestContext, px, size};
use gpui_component::Root;

use super::*;
use crate::{app::Command, ui};

struct Host(Entity<Sharing>);

impl gpui::Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let card = self.0.read(cx).card(cx);
        gpui::div().size_full().relative().child(gpui::div().w(px(196.)).children(card)).child(self.0.clone())
    }
}

pub struct Test<'a> {
    pub root: PathBuf,
    pub view: Entity<Sharing>,
    /// What the panel asked the window for.
    pub asked: Rc<RefCell<Vec<Command>>>,
    pub cx: &'a mut VisualTestContext,
}

impl<'a> Test<'a> {
    pub fn new(cx: &'a mut TestAppContext) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("sharing-view-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(name);
        fs::create_dir_all(&root).unwrap();
        cx.executor().allow_parking();
        cx.update(|cx| {
            gpui_component::init(cx);
            cx.set_reduce_motion(true);
            ui::theme::apply(&Settings { theme: Theme::Dark, ..Default::default() }, cx);
            Backend::install(Engine::new(&root.join("data")), cx);
        });
        let asked = Rc::new(RefCell::new(Vec::new()));
        let run: Run = {
            let asked = asked.clone();
            Rc::new(move |command, _, _| asked.borrow_mut().push(command))
        };
        let mut view = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let sharing = Sharing::join(run, window, cx);
            view = Some(sharing.clone());
            let host = cx.new(|cx| {
                cx.observe(&sharing, |_, _, cx| cx.notify()).detach();
                Host(sharing)
            });
            Root::new(host, window, cx)
        });
        cx.simulate_resize(size(px(1200.), px(900.)));
        cx.simulate_accessibility_activation();
        Self { root, view: view.unwrap(), asked, cx }
    }

    pub fn share(&mut self, items: &[&str]) {
        let items = items.iter().map(|name| self.root.join(name)).collect();
        self.cx.update(|window, cx| share(items, window, cx));
        self.until("the state of Windows", |view| view.windows_receiving.is_some());
    }

    /// As if the plugin runs and has said this.
    pub fn hear(&mut self, event: Nearby) {
        self.view.update(self.cx, |view, cx| {
            let search = view.shown_in.is_some();
            view.around = Some(Around { search, ended: false, _reader: Task::ready(()) });
            view.heard(event, false, cx);
        });
        self.draw();
    }

    pub fn page_says(&mut self, event: Nearby) {
        self.view.update(self.cx, |view, cx| view.heard(event, true, cx));
        self.draw();
    }

    pub fn until(&mut self, what: &str, is_so: impl Fn(&Sharing) -> bool) {
        let started = Instant::now();
        loop {
            self.cx.run_until_parked();
            if self.view.read_with(self.cx, |view, _| is_so(view)) {
                return self.draw();
            }
            assert!(started.elapsed() < Duration::from_secs(20), "waited in vain: {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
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

    pub fn press(&mut self, key: &'static str) {
        let keystroke = Keystroke::parse(key).unwrap();
        self.cx.simulate_event(gpui::KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        self.cx.simulate_event(gpui::KeyUpEvent { keystroke });
        self.draw();
    }

    pub fn heard(&mut self) -> String {
        self.draw();
        self.cx.update(|window, _| window.debug_a11y_tree_json()).unwrap()
    }

    pub fn states(&mut self) -> Vec<State> {
        self.view.read_with(self.cx, |view, _| view.works.iter().map(|work| work.state.clone()).collect())
    }
}

impl Drop for Test<'_> {
    fn drop(&mut self) {
        self.cx.cx.update(|cx| {
            stop(cx);
            Backend::install(Engine::new(std::path::Path::new("")), cx);
        });
        self.cx.run_until_parked();
        // The engine may still close its database.
        for _ in 0..100 {
            if fs::remove_dir_all(&self.root).is_ok() || !self.root.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
