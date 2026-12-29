//! Sharing with phones and PCs nearby: the panel, what is on its way, and requests from others.
//!
//! The whole app has one of these, because this PC is seen once by others. One window at a time shows its panel.

mod flow;
mod page;
mod panel;
mod rows;
#[cfg(test)]
#[path = "../../tests/unit/sharing/test_place.rs"]
mod test_place;
#[cfg(test)]
#[path = "../../tests/unit/sharing.rs"]
mod tests;
mod words;
mod work;

use std::{path::PathBuf, rc::Rc};

use backend_core::items::ItemPath;
use backend_engine::sharing::{Device, Met, Nearby, Receiving, Step};
use gpui::{AnyWindowHandle, App, Context, Entity, FocusHandle, Global, Task, Window, prelude::*};

use crate::app::{self, Backend, Run};
use page::Page;
use work::{State, What, Work};

struct Shared(Entity<Sharing>);

impl Global for Shared {}

pub struct Sharing {
    /// Every open window, and how it runs commands.
    windows: Vec<(AnyWindowHandle, Run)>,
    /// The window with the panel.
    shown_in: Option<AnyWindowHandle>,
    focus: FocusHandle,
    /// What the user wants to send. May be empty, to receive only.
    items: Rc<[ItemPath]>,
    /// Received files go here.
    downloads: Option<PathBuf>,
    around: Option<Around>,
    devices: Vec<Device>,
    /// Codes of what does not work now.
    limits: Vec<String>,
    page: Option<Page>,
    works: Vec<Work>,
    next_id: usize,
    /// Whether Windows itself takes files from other PCs.
    windows_receiving: Option<Receiving>,
    /// Reads that, or asks the user for files, or gets files ready for Windows.
    asking: [Task<()>; 3],
}

/// While this is there, others can see this PC.
struct Around {
    search: bool,
    /// The ids of the devices that are recognised.
    known: Vec<String>,
    /// It could not go on. The reason is among the limits.
    ended: bool,
    _reader: Task<()>,
}

/// Shows the panel to send `items`, or to receive when there are none.
pub fn share(items: Vec<ItemPath>, window: &mut Window, cx: &mut App) {
    let Some(shared) = cx.try_global::<Shared>().map(|shared| shared.0.clone()) else { return };
    shared.update(cx, |this, cx| {
        if !items.is_empty() {
            this.take(items);
        }
        this.show(window.window_handle(), cx);
        this.focus.focus(window, cx);
    });
}

/// Shows or hides this PC, as the panel and the settings want it now.
pub fn follow(cx: &mut App) {
    change(cx, |this, cx| {
        this.follow(cx);
        // The panel shows the setting.
        cx.notify();
    });
}

/// Whether files are on their way.
pub fn is_working(cx: &App) -> bool {
    cx.try_global::<Shared>().is_some_and(|shared| shared.0.read(cx).is_working())
}

/// Ends everything at once. Half received files are removed.
pub fn stop(cx: &mut App) {
    change(cx, |this, _| {
        this.works.clear();
        (this.page, this.around) = (None, None);
    });
}

/// What a closed window leaves behind. Returns whether files are still on their way.
pub fn window_closed(cx: &mut App) -> bool {
    let open = cx.windows();
    change(cx, |this, cx| {
        this.windows.retain(|(window, _)| open.contains(window));
        if this.shown_in.is_some_and(|window| !open.contains(&window)) {
            this.hide(cx);
        }
        if open.is_empty() && this.page.as_ref().is_some_and(|page| !page.is_moving()) {
            this.page = None;
        }
        this.follow(cx);
    });
    is_working(cx)
}

fn change(cx: &mut App, work: impl FnOnce(&mut Sharing, &mut Context<Sharing>)) {
    if let Some(shared) = cx.try_global::<Shared>().map(|shared| shared.0.clone()) {
        shared.update(cx, work);
    }
}

impl Sharing {
    /// The one of the app, which then knows this window too.
    pub fn join(run: Run, window: &Window, cx: &mut App) -> Entity<Self> {
        let shared = cx.try_global::<Shared>().map(|shared| shared.0.clone()).unwrap_or_else(|| {
            let shared = cx.new(Self::new);
            cx.set_global(Shared(shared.clone()));
            shared
        });
        shared.update(cx, |this, _| this.windows.push((window.window_handle(), run)));
        shared
    }

    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            windows: Vec::new(),
            shown_in: None,
            focus: cx.focus_handle(),
            items: Rc::default(),
            downloads: Backend::engine(cx).shell.downloads(),
            around: None,
            devices: Vec::new(),
            limits: Vec::new(),
            page: None,
            works: Vec::new(),
            next_id: 0,
            windows_receiving: None,
            asking: [Task::ready(()), Task::ready(()), Task::ready(())],
        }
    }

    fn is_working(&self) -> bool {
        self.works.iter().any(Work::is_running) || self.page.as_ref().is_some_and(Page::is_moving)
    }

    fn work(&mut self, id: usize) -> Option<&mut Work> {
        self.works.iter_mut().find(|work| work.id == id)
    }

    /// Goes on with these files. A page that no phone has opened yet would still give the old ones.
    fn take(&mut self, items: Vec<ItemPath>) {
        self.items = items.into();
        if self.page.as_ref().is_some_and(|page| page.by.is_none()) {
            self.page = None;
        }
    }

    fn show(&mut self, window: AnyWindowHandle, cx: &mut Context<Self>) {
        self.shown_in = Some(window);
        self.read_windows(cx);
        self.follow(cx);
        cx.notify();
    }

    /// What runs goes on. Nobody can see a question or a code any more, so these end.
    fn hide(&mut self, cx: &mut Context<Self>) {
        self.shown_in = None;
        self.items = Rc::default();
        for id in self.works.iter().filter(|work| work.state == State::Asking).map(|work| work.id).collect::<Vec<_>>() {
            self.close(id, cx);
        }
        self.works.retain(Work::is_running);
        if self.page.as_ref().is_some_and(|page| page.by.is_none() || page.has_ended) {
            self.page = None;
        }
        self.follow(cx);
        cx.notify();
    }

    /// Something came from the plugin, about devices nearby or about the page.
    fn heard(&mut self, event: Nearby, from_page: bool, cx: &mut Context<Self>) {
        cx.notify();
        match event {
            Nearby::Devices(mut devices) => {
                // The panel grows upwards. With new ones on top, no other moves away under the pointer.
                let place = |new: &Device| self.devices.iter().position(|old| old.id == new.id).map_or(0, |at| at + 1);
                devices.sort_by_key(place);
                self.devices = devices;
                self.limits.retain(|code| code != "no_network");
            }
            Nearby::Limited(code) if from_page => {
                if let Some(page) = &mut self.page {
                    page.problem = Some(code);
                }
            }
            Nearby::Limited(code) if self.limits.contains(&code) => {}
            Nearby::Limited(code) => self.limits.push(code),
            Nearby::Page(open) => {
                if let Some(page) = &mut self.page {
                    page.opened(open);
                }
            }
            Nearby::Opened { by, code } => {
                if let Some(page) = &mut self.page {
                    (page.by, page.code) = (Some(by), code);
                }
            }
            Nearby::Giving(step) => {
                if let Some(page) = &mut self.page {
                    page.step = Some(step);
                }
            }
            Nearby::Request(request) => {
                let (met, code) = (request.met.clone(), request.code.clone());
                let is_trusted = Backend::engine(cx).settings.read(|settings| {
                    let is_it = |id: &String| settings.known_devices.iter().any(|one| one.id == *id && one.is_trusted);
                    matches!(&met, Met::Known(id) if is_it(id))
                });
                let id = self.add(What::Receive { request, from_page }, State::Asking, Task::ready(()));
                self.meet(id, met, code);
                if is_trusted {
                    self.accept(id, cx);
                }
                self.tell(id, cx);
            }
            Nearby::Receiving { request, step } => {
                let id = self.works.iter().find(|work| work.request() == Some(request)).map(|work| work.id);
                if let Some(id) = id {
                    self.step(id, step, cx);
                }
            }
        }
    }

    fn add(&mut self, what: What, state: State, reader: Task<()>) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        let (code, met) = (String::new(), Met::Stranger);
        self.works.push(Work { id, what, state, code, met, is_remembered: false, _reader: reader });
        id
    }

    /// Who is on the other side.
    fn meet(&mut self, id: usize, met: Met, code: String) {
        if let Some(work) = self.work(id) {
            (work.met, work.code) = (met, code);
        }
    }

    /// A question needs a window. It never takes the keyboard from what the user is doing.
    fn tell(&mut self, id: usize, cx: &mut Context<Self>) {
        let active = cx.active_window().filter(|active| self.windows.iter().any(|(window, _)| window == active));
        let Some(window) = self.shown_in.or(active).or(self.windows.last().map(|(window, _)| *window)) else {
            // Nobody can answer.
            return self.close(id, cx);
        };
        self.show(window, cx);
        // Later, because that window may be the one that is being updated.
        cx.defer(move |cx| {
            // It may be closing. Then the question ends with it.
            let _ = window.update(cx, |_, window, _| {
                if !window.is_window_active() {
                    window.request_attention();
                }
            });
        });
    }

    fn step(&mut self, id: usize, step: Step, cx: &mut Context<Self>) {
        if let Step::Waiting { code, met } = &step {
            self.meet(id, met.clone(), code.clone());
        }
        let Some(work) = self.work(id) else { return };
        work.state = State::Running(step);
        if !work.is_running() {
            self.ended(cx);
        }
        cx.notify();
    }

    fn ended(&mut self, cx: &mut Context<Self>) {
        self.follow(cx);
        if self.windows.is_empty() && !self.is_working() {
            // The app was only waiting for this.
            cx.defer(app::window_closed);
        }
    }
}
