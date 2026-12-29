//! What the panel starts and stops.

use backend_engine::{
    Running,
    sharing::{Device, Kind, Met, Nearby, Shareable, Sharing as Engine, Step},
};
use gpui::{App, AsyncApp, Context, PathPromptOptions, Task};

use super::{Around, Page, Sharing, State, What, words};
use crate::{
    app::{self, Backend, answer, read_each, read_to_end},
    window,
};

/// Where files go that the user still has to choose.
#[derive(Clone)]
pub enum To {
    /// The user says it afterwards.
    Later,
    Device(Device),
}

/// No window can open during a test, in front of whoever uses the PC.
#[cfg(not(test))]
fn show_windows(engine: &Engine, files: Shareable) -> Result<(), &'static str> {
    engine.show_windows(files)
}

#[cfg(test)]
fn show_windows(_: &Engine, _: Shareable) -> Result<(), &'static str> {
    Err("failed")
}

impl Sharing {
    /// Starts, changes or stops that others can see this PC.
    pub(super) fn follow(&mut self, cx: &mut Context<Self>) {
        let (receives, known) = Backend::engine(cx).settings.read(|settings| {
            let known: Vec<_> = settings.known_devices.iter().map(|device| device.id.clone()).collect();
            (settings.receive_nearby, known)
        });
        let search = self.shown_in.is_some();
        let wanted = (search || receives && !self.windows.is_empty()).then_some(search);
        // A new start would cut off what comes in. This is asked again when that has ended.
        let is_busy = self.works.iter().any(|work| work.needs_nearby());
        let now = self.around.as_ref();
        if is_busy || wanted == now.map(|around| around.search) && now.is_none_or(|around| around.known == known) {
            return;
        }
        // The old one ends first.
        self.around = None;
        self.devices.clear();
        // What Windows said is about its own window and not about this search. It goes when the panel closes.
        self.limits.retain(|code| search && code == "no_windows_sharing");
        cx.notify();
        let Some(search) = wanted else { return };
        let Some(into) = self.downloads.clone() else {
            self.limits.push("folder_missing".into());
            self.around = Some(Around { search, known, ended: true, _reader: Task::ready(()) });
            return;
        };
        let started = Backend::engine(cx).sharing.nearby(into, search);
        let ended = started.is_err();
        let reader = self.listen(started, false, cx);
        self.around = Some(Around { search, known, ended, _reader: reader });
    }

    fn listen(
        &mut self,
        started: std::io::Result<Running<Nearby>>,
        from_page: bool,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let Ok(events) = started else {
            // Windows gave us no thread.
            self.heard(Nearby::Limited("failed".into()), from_page, cx);
            return Task::ready(());
        };
        read_to_end(
            events,
            cx,
            move |this, event, cx| this.heard(event, from_page, cx),
            move |this, cx| {
                match (&mut this.around, &mut this.page) {
                    (_, Some(page)) if from_page => page.has_ended = true,
                    (Some(around), _) if !from_page => around.ended = true,
                    _ => {}
                }
                this.ended(cx);
                cx.notify();
            },
        )
    }

    pub(super) fn look_again(&mut self, cx: &mut Context<Self>) {
        self.around = None;
        self.follow(cx);
    }

    pub(super) fn send(&mut self, device: Device, cx: &mut Context<Self>) {
        if self.items.is_empty() {
            return self.choose(To::Device(device), cx);
        }
        if device.kind == Kind::Windows {
            return self.send_with_windows(cx);
        }
        if self.is_sending_to(&device.id) {
            return;
        }
        let items = self.items.clone();
        let first = Step::Waiting { code: String::new(), met: Met::Stranger };
        let id = self.add(
            What::Send { device: device.clone(), items: items.clone() },
            State::Running(first),
            Task::ready(()),
        );
        cx.notify();
        let Ok(steps) = Backend::engine(cx).sharing.send(device, items.to_vec()) else {
            return self.step(id, Step::Failed("failed".into()), cx);
        };
        let reader = read_each(steps, cx, move |this, step, cx| this.step(id, step, cx));
        if let Some(work) = self.work(id) {
            work._reader = reader;
        }
    }

    /// A device that comes back after a break has another number.
    pub(super) fn send_again(&mut self, device: Device, cx: &mut Context<Self>) {
        let is_same = |now: &&Device| (&now.name, now.kind, &now.known) == (&device.name, device.kind, &device.known);
        let is_there = self.devices.iter().any(|now| now.id == device.id && now.known == device.known);
        // Phones that hide their name are all alike.
        let again = self.devices.iter().find(is_same).filter(|_| !is_there && !device.name.is_empty()).cloned();
        self.send(again.unwrap_or(device), cx);
    }

    /// Knows the device from now on. It has to do the same with this PC.
    pub(super) fn remember(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(work) = self.work(id) else { return };
        let Some(device) = work.to_remember().cloned() else { return };
        work.is_remembered = true;
        let name = words::other_side(work);
        let saving = Backend::engine(cx).sharing.remember(device, name);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let failed = match saving {
                Ok(saving) => saving.next().await,
                Err(_) => Some("not_remembered"),
            };
            // The app may be ending.
            let _ = this.update(cx, |this, cx| {
                if failed.is_some() {
                    if let Some(work) = this.work(id) {
                        work.is_remembered = false;
                    }
                    window::tell("sharing.not_remembered", cx);
                }
                this.follow(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn is_sending_to(&self, device: &str) -> bool {
        self.works.iter().any(|work| match &work.what {
            What::Send { device: other, .. } => other.id == device && work.is_running(),
            What::Receive { .. } => false,
        })
    }

    /// Windows' own window does the rest: it finds the PCs, asks them and shows how far it is.
    pub(super) fn send_with_windows(&mut self, cx: &mut Context<Self>) {
        if self.items.is_empty() {
            return self.choose(To::Device(words::windows_device()), cx);
        }
        self.limits.retain(|code| code != "no_windows_sharing");
        let title = words::items(&self.items);
        let engine = Backend::engine(cx).sharing;
        let ready = engine.for_windows(self.items.to_vec(), title);
        self.asking[2] = cx.spawn(async move |this, cx| {
            let files = answer(ready, "failed", "failed").await;
            // Outside of any update, because the window gets events meanwhile.
            let shown = files.and_then(|files| show_windows(&engine, files));
            if shown.is_err() {
                // The app may be ending.
                let _ = this.update(cx, |this, cx| {
                    this.limits.push("no_windows_sharing".into());
                    cx.notify();
                });
            }
        });
    }

    /// Asks for files with Windows' own window, then goes on with them.
    pub(super) fn choose(&mut self, to: To, cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: true, directories: false, multiple: true, prompt: None };
        let chosen = cx.prompt_for_paths(options);
        self.asking[1] = cx.spawn(async move |this, cx: &mut AsyncApp| {
            // Without files the user has changed their mind.
            let Ok(Ok(Some(files))) = chosen.await else { return };
            let _ = this.update(cx, |this, cx| {
                this.take(files);
                match to {
                    To::Device(device) if !this.items.is_empty() => this.send(device, cx),
                    _ => {}
                }
                cx.notify();
            });
        });
    }

    pub(super) fn open_page(&mut self, cx: &mut Context<Self>) {
        // The old one ends first.
        self.page = None;
        let mut page = Page::new(self.items.clone());
        let Some(into) = self.downloads.clone() else {
            (page.problem, page.has_ended) = (Some("folder_missing".into()), true);
            self.page = Some(page);
            return cx.notify();
        };
        let started = Backend::engine(cx).sharing.page(self.items.to_vec(), into);
        page.has_ended = started.is_err();
        self.page = Some(page);
        let reader = self.listen(started, true, cx);
        if let Some(page) = &mut self.page {
            page.reader = reader;
        }
        cx.notify();
    }

    pub(super) fn close_page(&mut self, cx: &mut Context<Self>) {
        self.page = None;
        self.works.retain(|work| !matches!(work.what, What::Receive { from_page: true, .. }));
        cx.notify();
    }

    pub(super) fn accept(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(work) = self.work(id) else { return };
        let (What::Receive { request, .. }, State::Asking) = (&work.what, &work.state) else { return };
        let (request, total) = (request.id, request.bytes);
        work.state = State::Running(Step::Moving { done: 0, total });
        self.answer(id, request, true, cx);
        cx.notify();
    }

    /// Says no, stops it, or puts away what has ended.
    pub(super) fn close(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(at) = self.works.iter().position(|work| work.id == id) else { return };
        let work = self.works.remove(at);
        if let Some(request) = work.request().filter(|_| work.is_running() || work.state == State::Asking) {
            self.answer(id, request, false, cx);
        }
        self.ended(cx);
        cx.notify();
    }

    fn answer(&mut self, id: usize, request: u64, accept: bool, cx: &mut Context<Self>) {
        let answering = Backend::engine(cx).sharing.answer(request, accept);
        cx.spawn(async move |this, cx| {
            let failed = match answering {
                Ok(answering) => answering.next().await,
                Err(_) => Some("failed".into()),
            };
            if let Some(code) = failed {
                // A "no" that nobody hears has ended anyway, and what has arrived stays so.
                let _ = this.update(cx, |this, cx| {
                    if this.work(id).is_some_and(|work| work.is_running()) {
                        this.step(id, Step::Failed(code), cx);
                    }
                });
            }
        })
        .detach();
    }

    pub(super) fn read_windows(&mut self, cx: &mut Context<Self>) {
        let Ok(reading) = Backend::engine(cx).sharing.windows_receiving() else { return };
        self.asking[0] = cx.spawn(async move |this, cx| {
            let state = reading.next().await;
            let _ = this.update(cx, |this, cx| {
                this.windows_receiving = state;
                cx.notify();
            });
        });
    }
}

pub fn receive_always(is_on: bool, cx: &mut App) {
    app::change_settings(move |settings| settings.receive_nearby = is_on, cx);
}
