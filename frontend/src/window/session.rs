//! Keeps what is open for the next start, and brings it back. Also the tabs that were closed.
//!
//! Only the tab in front of the first window is read before that window shows. The other windows follow
//! after its first frame, and the other tabs when they are chosen.

use std::time::Duration;

use backend_core::{
    logs::{Job, events},
    navigation::{ClosedTab, SavedSession, SavedTab, SavedWindow, Tab, Tabs},
    settings::StartIn,
};
use backend_engine::last_session::LastTime;
use gpui::{Anchor, App, Context, Global, InteractiveElement, Task, Window};
use gpui_component::{WindowExt, button::Button, notification::Notification};

use super::{MainWindow, going::Missing, opening, remember};
use crate::{
    app::Backend,
    ui::{controls::text_button, text::t},
};

/// Many changes in a row are saved together.
const REST: Duration = Duration::from_secs(2);
/// The first save says that the last session came back well, so it waits until that is clear.
const PROOF: Duration = Duration::from_secs(10);

/// What is not on screen but can come back.
#[derive(Default)]
struct Kept {
    /// Closed tabs. Its windows are those of the last time, as long as nobody brought them back.
    session: SavedSession,
    /// The last window of this run, while none is open.
    own: Vec<SavedWindow>,
    /// Windows that open once the first one is on screen, and the job that ends with them.
    waiting: Option<(Vec<SavedWindow>, Job)>,
    save: Option<Task<()>>,
    was_saved: bool,
    is_quitting: bool,
}

impl Global for Kept {}

/// Everything about the last time that this start has not asked for yet.
struct OfferNote;

/// Opens the first window: as it was the last time, or as the user chose. `start` ends with the first frame.
pub fn open_first(start: Job, cx: &mut App) {
    let wants = Backend::engine(cx).settings.read(|settings| settings.start_in == StartIn::LastTime);
    let kept = cx.default_global::<Kept>();
    // The last window closed a while ago, and the app stayed ready since then.
    let own = std::mem::take(&mut kept.own);
    let last =
        if own.is_empty() { Backend::engine(cx).last_session.take() } else { LastTime::Session(own_session(own)) };
    let message = match last {
        LastTime::Session(session) if wants && !session.windows.is_empty() => {
            cx.default_global::<Kept>().session.closed.splice(0..0, session.closed);
            return bring_back(session.windows, Some(start), cx);
        }
        LastTime::Nothing => None,
        LastTime::Session(session) => {
            set_aside(session, cx);
            None
        }
        LastTime::Crashed(session) => {
            let has_tabs = wants && !session.windows.is_empty();
            set_aside(session, cx);
            has_tabs.then_some(true)
        }
        LastTime::Broken(code) => {
            Job::start(events::SESSION_RESTORE).failed(code);
            wants.then_some(false)
        }
    };
    let opened = opening::open(opening::start_place(cx), start, cx);
    let Some(is_offer) = message else { return opened.detach() };
    cx.spawn(async move |cx| {
        if opened.await {
            cx.update(|cx| if is_offer { offer(cx) } else { opening::tell("window.session.broken", cx) });
        }
    })
    .detach();
}

fn own_session(windows: Vec<SavedWindow>) -> SavedSession {
    SavedSession { windows, closed: Vec::new() }
}

/// Keeps the last time for Ctrl Shift T and for the command that brings all of it back.
fn set_aside(mut session: SavedSession, cx: &mut App) {
    let windows = session.windows.clone();
    session.close_all();
    let kept = &mut cx.default_global::<Kept>().session;
    kept.windows = windows;
    // What was closed in this run is newer.
    kept.closed.splice(0..0, session.closed);
}

/// Asks before it brings back what may have ended the app.
fn offer(cx: &mut App) {
    let Some((handle, view)) = opening::windows(cx).first().cloned() else { return };
    // A window that is closing needs no offer.
    let _ = handle.update(cx, |_, window, cx| {
        let note = Notification::new().id::<OfferNote>().message(t("window.session.crashed"));
        let note = note.placement(Anchor::BottomCenter).action(move |_, _, cx| {
            let view = view.clone();
            let button: Button = text_button("bring-back", t("window.session.bring_back"), true, cx);
            button.debug_selector(|| "bring-back".into()).on_click(cx.listener(move |note, _, window, cx| {
                note.dismiss(window, cx);
                let _ = view.update(cx, |_, cx| cx.defer(bring_back_last));
            }))
        });
        window.push_notification(note, cx);
    });
}

/// Whether there is a closed tab, and whether the last session waits to be brought back.
pub(super) fn can_bring_back(cx: &App) -> (bool, bool) {
    let kept = cx.try_global::<Kept>().map(|kept| &kept.session);
    kept.map_or((false, false), |kept| (!kept.closed.is_empty(), !kept.windows.is_empty()))
}

/// Opens the windows of the last time beside those that are there.
pub(super) fn bring_back_last(cx: &mut App) {
    let kept = &mut cx.default_global::<Kept>().session;
    let windows = std::mem::take(&mut kept.windows);
    let is_back = |closed: &ClosedTab| windows.iter().any(|window| window.tabs.contains(&closed.tab));
    kept.closed.retain(|closed| !is_back(closed));
    if !windows.is_empty() {
        bring_back(windows, None, cx);
    }
}

/// The window used last comes first, with the start-up job. The others wait for its first frame.
fn bring_back(mut windows: Vec<SavedWindow>, start: Option<Job>, cx: &mut App) {
    let job = Job::start(events::SESSION_RESTORE);
    let Some(front) = windows.pop() else { return };
    let is_start = start.is_some();
    open_saved(front, start, cx).detach();
    cx.default_global::<Kept>().waiting = Some((windows, job));
    if !is_start {
        open_waiting(cx);
    }
}

fn open_saved(saved: SavedWindow, start: Option<Job>, cx: &mut App) -> Task<bool> {
    let bounds = saved.place.and_then(|place| remember::place_of(place, cx));
    // The session was read with a check, so there is always a tab.
    let Some(tabs) = Tabs::restore(saved.tabs, saved.active) else { return Task::ready(false) };
    opening::open_window(opening::New { tabs, start, bounds, is_restored: true, workspace: saved.workspace }, cx)
}

/// Opens the other windows of the session behind the first one. Called once that is on screen.
pub fn open_waiting(cx: &mut App) {
    let Some((windows, job)) = cx.default_global::<Kept>().waiting.take() else { return };
    let count = windows.len() as u64 + 1;
    if windows.is_empty() {
        return job.done(Some(count));
    }
    let front = opening::windows(cx).into_iter().next();
    cx.spawn(async move |cx| {
        for window in windows {
            cx.update(|cx| open_saved(window, None, cx)).await;
        }
        cx.update(|cx| {
            if let Some((handle, _)) = front {
                // It may be closed again by now.
                let _ = handle.update(cx, |_, window, cx| {
                    window.activate_window();
                    opening::came_to_front(window, cx);
                });
            }
        });
        job.done(Some(count));
    })
    .detach();
}

/// Saves everything that is open, a little later. Nothing wakes the app while nothing changes.
pub(super) fn changed(cx: &mut App) {
    let kept = cx.default_global::<Kept>();
    if kept.save.is_some() || kept.is_quitting {
        return;
    }
    let wait = if kept.was_saved { REST } else { PROOF };
    let later = cx.spawn(async move |cx| {
        cx.background_executor().timer(wait).await;
        cx.update(save);
    });
    cx.default_global::<Kept>().save = Some(later);
}

/// Saves what is open now. The disk is left to another thread.
fn save(cx: &mut App) {
    let windows: Vec<SavedWindow> = opening::windows(cx)
        .into_iter()
        .rev()
        .filter_map(|(_, view)| view.read_with(cx, |view, cx| view.saved(cx)).ok())
        .filter(|window| !window.tabs.is_empty())
        .collect();
    write(windows, cx);
}

fn write(windows: Vec<SavedWindow>, cx: &mut App) {
    let engine = Backend::engine(cx);
    engine.workspaces.keep(&windows);
    let store = engine.last_session;
    // A start that opened a folder never asked for the last time. Its tabs must not be lost.
    if let LastTime::Session(session) | LastTime::Crashed(session) = store.take() {
        set_aside(session, cx);
    }
    let kept = cx.default_global::<Kept>();
    (kept.save, kept.was_saved) = (None, true);
    store.save(SavedSession { windows, closed: kept.session.closed.clone() });
}

/// Like a new start of the app.
#[cfg(test)]
pub(super) fn forget(cx: &mut App) {
    cx.set_global(Kept::default());
}

/// Before the app ends, while its windows are still there. Then the engine writes the rest.
pub fn quit(cx: &mut App) {
    if cx.default_global::<Kept>().is_quitting {
        return;
    }
    if !opening::windows(cx).is_empty() {
        save(cx);
    }
    cx.global_mut::<Kept>().is_quitting = true;
}

/// The last window that closes is what the next start brings back. The tabs of any other are closed tabs.
pub(super) fn window_closed(this: &MainWindow, cx: &mut App) {
    if cx.default_global::<Kept>().is_quitting || !cx.has_global::<Backend>() {
        return;
    }
    let window = this.saved(cx);
    let is_last = opening::windows(cx).is_empty();
    let kept = &mut cx.default_global::<Kept>().session;
    if is_last {
        let windows = if window.tabs.is_empty() { Vec::new() } else { vec![window] };
        write(windows.clone(), cx);
        cx.default_global::<Kept>().own = windows;
    } else {
        add_closed(vec![window.clone()], kept);
        Backend::engine(cx).workspaces.keep(&[window]);
        changed(cx);
    }
}

/// Makes closed tabs of these windows, newer than all others.
fn add_closed(windows: Vec<SavedWindow>, kept: &mut SavedSession) {
    let mut closed = own_session(windows);
    closed.close_all();
    for ClosedTab { tab, at } in closed.closed {
        kept.add_closed(tab, at);
    }
}

/// The tabs of a window that shows something else now.
pub(super) fn add_closed_tabs(window: SavedWindow, cx: &mut App) {
    add_closed(vec![window], &mut cx.default_global::<Kept>().session);
}

/// A window opens for something else than the last time, such as a folder that another program asks for.
pub(super) fn opens_anew(cx: &mut App) {
    let kept = cx.default_global::<Kept>();
    let own = std::mem::take(&mut kept.own);
    if !own.is_empty() {
        kept.session.windows.clone_from(&own);
        add_closed(own, &mut kept.session);
    }
}

impl MainWindow {
    /// Everything in this window that can be brought back.
    pub(super) fn saved(&self, cx: &App) -> SavedWindow {
        let front = self.tabs.active().map(Tab::id);
        let active = self.tabs.all().iter().position(|tab| Some(tab.id()) == front).unwrap_or_default();
        let tabs = self.tabs.all().iter().map(|tab| self.saved_tab(tab, cx)).collect();
        SavedWindow { place: self.place, tabs, active, workspace: self.workspace.clone() }
    }

    /// With the scroll and selection as they are on screen now.
    fn saved_tab(&self, tab: &Tab, cx: &App) -> SavedTab {
        let mut saved = tab.save();
        for pane in &mut saved.panes {
            if let Some((scroll, selection)) = self.panes.get(&(tab.id(), pane.side)).and_then(|pane| pane.position(cx))
                && let Some(visit) = pane.visits.get_mut(pane.current)
            {
                (visit.scroll, visit.selection) = (scroll, selection);
            }
        }
        saved
    }

    /// Keeps a tab that is about to close.
    pub(super) fn keep_closed(&self, tab: &Tab, cx: &mut App) {
        let at = self.tabs.all().iter().position(|other| other.id() == tab.id()).unwrap_or_default();
        let saved = self.saved_tab(tab, cx);
        cx.default_global::<Kept>().session.add_closed(saved, at);
        changed(cx);
    }

    /// Opens the tab that was closed last, where it was.
    pub(super) fn reopen_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ClosedTab { tab, at }) = cx.default_global::<Kept>().session.closed.pop() else { return };
        let Some(tab) = Tab::restore(tab) else { return };
        self.unchecked.insert(tab.id());
        self.tabs.insert(tab, at);
        self.show_tab(window, cx);
    }

    /// The folders of a tab that comes back may be gone since. They are looked at when it is first shown.
    pub(super) fn check_restored(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.tabs.active().map(Tab::id).filter(|id| self.unchecked.remove(id)) else { return };
        for key in self.keys_of(id) {
            self.check_pane(key, Missing::Restored, window, cx);
        }
    }
}
