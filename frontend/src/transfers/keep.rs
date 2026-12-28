//! File work does not end with its window. Another window takes it over, now or once one opens.

use std::time::Duration;

use backend_engine::operations::{Event, Job};
use gpui::{App, Context, Entity, Global, Task, Window, prelude::*};
use gpui_component::WindowExt;

use super::{
    Rc, Transfers, Work,
    confirm::{WIDTH, body},
    parts::{question, sheet},
    stopped,
};
use crate::{
    app,
    ui::{controls::text_button, text::t, theme::colors},
};

/// How often to look whether stopped work has ended, before the windows close without it.
const STOP_LIMIT: u32 = 60;
const LOOK_EVERY: Duration = Duration::from_millis(50);

/// The file work of every open window, and work that waits for a window.
#[derive(Default)]
struct Everywhere(Vec<Entity<Transfers>>);

impl Global for Everywhere {}

/// Whether file work runs in any window, or without one.
pub fn is_working(cx: &App) -> bool {
    let all = cx.try_global::<Everywhere>();
    all.is_some_and(|all| all.0.iter().any(|one| one.read(cx).running() > 0))
}

/// Gives the work of closed windows to an open one, or lets it go on alone. Returns whether work still runs.
///
/// With `is_reachable` a window can open later. If not, nobody could answer a question, so that work stops.
pub fn window_closed(is_reachable: bool, cx: &mut App) -> bool {
    let windows = cx.windows();
    let all = std::mem::take(&mut cx.default_global::<Everywhere>().0);
    let (open, closed): (Vec<_>, Vec<_>) = all.into_iter().partition(|one| windows.contains(&one.read(cx).window));
    for one in &closed {
        one.update(cx, |one, _| one.leave_window());
    }
    let active = cx.active_window();
    let next = open.iter().find(|one| Some(one.read(cx).window) == active).or(open.last()).cloned();
    cx.global_mut::<Everywhere>().0 = open.into_iter().chain(closed).collect();
    if let Some(next) = next {
        // When it is closing too, this runs again after it.
        let _ = next.read(cx).window.update(cx, |_, window, cx| next.update(cx, |next, cx| next.take_left(window, cx)));
    }
    let mut all = std::mem::take(&mut cx.global_mut::<Everywhere>().0);
    all.retain(|one| windows.contains(&one.read(cx).window) || !one.read(cx).works.is_empty());
    if windows.is_empty() && !is_reachable {
        for job in all.iter().flat_map(|one| &one.read(cx).works).filter(|work| work.question.is_some()) {
            job.job.iter().for_each(|job| job.stop());
        }
    }
    cx.global_mut::<Everywhere>().0 = all;
    is_working(cx)
}

/// Ends the app. Running work is stopped only after a clear yes.
pub fn quit(window: &mut Window, cx: &mut App) {
    if !is_working(cx) {
        return cx.quit();
    }
    let safe = cx.focus_handle();
    let focus = safe.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let (title, why) = (t("transfers.quit"), t("transfers.quit.why"));
        let head = question("warning", colors(cx).danger, title.into(), why.into(), cx);
        let no = text_button("transfers-stay", t("transfers.quit.no"), true, cx)
            .track_focus(&safe)
            .debug_selector(|| "transfers-stay".into())
            .on_click(|_, window, cx| window.close_dialog(cx));
        let yes = text_button("transfers-quit", t("transfers.quit.yes"), false, cx)
            .debug_selector(|| "transfers-quit".into())
            .on_click(|_, window, cx| {
                window.close_dialog(cx);
                stop_and_quit(cx);
            });
        sheet(dialog, WIDTH, 24., title, body(head, None::<gpui::Div>, [no, yes]), cx)
            .centered()
            .overlay_closable(false)
    });
    focus.focus(window, cx);
}

fn stop_and_quit(cx: &mut App) {
    for one in &cx.default_global::<Everywhere>().0.clone() {
        one.read(cx).works.iter().filter_map(|work| work.job.as_ref()).for_each(|job| job.stop());
    }
    cx.spawn(async move |cx| {
        // A half written file is removed before the work ends. The app never ends in the middle of an item: that could
        // leave it half done, and Windows then slows down the file operations of every other program.
        let mut looks = 0;
        while cx.update(|cx| is_working(cx)) {
            looks += 1;
            if looks == STOP_LIMIT {
                cx.update(close_windows);
            } else if looks > STOP_LIMIT && !cx.update(|cx| cx.windows().is_empty()) {
                // The user has opened the app again, so it stays.
                return;
            }
            cx.background_executor().timer(LOOK_EVERY).await;
        }
        cx.update(|cx| cx.quit());
    })
    .detach();
}

/// A slow drive may take long to let go. Until then the app goes on without a window.
fn close_windows(cx: &mut App) {
    for window in cx.windows() {
        // One that is closing already is no loss.
        let _ = window.update(cx, |_, window, _| window.remove_window());
    }
}

impl Transfers {
    /// Makes it known to the other windows, and takes over what has no window.
    pub(super) fn join(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.entity();
        cx.default_global::<Everywhere>().0.push(this);
        // Questions need the finished window.
        cx.defer_in(window, Self::take_left);
    }

    fn take_left(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (windows, me) = (cx.windows(), cx.entity_id());
        for one in cx.default_global::<Everywhere>().0.clone() {
            if one.entity_id() != me && !windows.contains(&one.read(cx).window) {
                let works = one.update(cx, |one, _| std::mem::take(&mut one.works));
                works.into_iter().for_each(|work| self.take_over(work, window, cx));
            }
        }
    }

    fn take_over(&mut self, mut work: Work, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.next_id;
        self.next_id += 1;
        work.id = id;
        work.shown = true;
        if let Some(job) = &work.job {
            work._readers = [listen(id, job.clone(), cx), Task::ready(())];
        } else {
            self.panel = self.panel.told();
        }
        let (asks, stopped) = (work.question.is_some(), work.job.is_none() && stopped::needs_dialog(&work));
        if stopped {
            stopped::open(cx.weak_entity(), &work, window, cx);
        }
        self.works.push(work);
        // It does nothing while the work runs.
        self.find_holders(id, cx);
        if asks {
            self.ask(id, window, cx);
        }
        cx.notify();
    }

    /// The pictures and dialogs went with the window. The questions stay open.
    fn leave_window(&mut self) {
        for work in &mut self.works {
            (work.conflict, work.dialog) = (None, None);
        }
    }
}

/// Follows a job, with or without a window.
pub(super) fn listen(id: usize, job: Rc<Job>, cx: &mut Context<Transfers>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        while let Some(event) = job.next().await {
            let Ok(place) = this.read_with(cx, |this, _| this.window) else { return };
            let mut event = Some(event);
            let _ = place.update(cx, |_, window, cx| {
                this.update(cx, |this, cx| event.take().map(|event| this.heard(id, event, Some(window), cx)))
            });
            // Still here when the window is closed.
            let Some(event) = event else { continue };
            let matters = matches!(event, Event::Ask(_) | Event::Finished(_));
            if this.update(cx, |this, cx| this.heard(id, event, None, cx)).is_err() {
                return;
            }
            if matters {
                cx.update(app::window_closed);
            }
        }
    })
}
