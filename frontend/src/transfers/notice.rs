//! Tells about long work that ended while the user is in another app.

use std::time::Duration;

use gpui::Context;

use super::{Transfers, Work, words};
use crate::{app::Backend, ui::text::t};

/// Who waited less than this has seen it start and end.
const LONG: Duration = Duration::from_secs(10);

/// What the message says, or `None` when there is nothing worth a message.
fn message(work: &Work, took: Duration) -> Option<[String; 2]> {
    if took < LONG || work.summary.cancelled {
        return None;
    }
    Some(ended(work))
}

/// How work ended, and what it was.
pub(super) fn ended(work: &Work) -> [String; 2] {
    let title = if work.has_news() { t("transfers.card.news") } else { t("transfers.notice.done") };
    [title.into(), words::told(work).0]
}

impl Transfers {
    /// Call it once, when the work has ended.
    pub(super) fn tell_end(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(message) = self.work(id).and_then(|work| message(work, work.started.elapsed())) else { return };
        if cx.active_window().is_none() && Backend::engine(cx).settings.read(|settings| settings.tell_when_done) {
            show(message, self.window, cx);
        }
    }
}

/// A click on the message brings the window back.
#[cfg(not(test))]
fn show([title, text]: [String; 2], window: gpui::AnyWindowHandle, cx: &mut Context<Transfers>) {
    // Without a thread there is no message, and the panel still tells it.
    let Ok(job) = Backend::engine(cx).shell.show_notice(title, text) else { return };
    cx.spawn(async move |_, cx| {
        if job.next().await.is_some() {
            cx.update(|cx| {
                let place = Some(window).filter(|window| cx.windows().contains(window));
                match place.or_else(|| cx.windows().first().copied()) {
                    // It may be closing at this moment.
                    Some(window) => _ = window.update(cx, |_, window, _| window.activate_window()),
                    None => crate::app::open_window(cx),
                }
            });
        }
    })
    .detach();
}

/// A test must not show anything on the screen of its user.
#[cfg(test)]
fn show(message: [String; 2], _: gpui::AnyWindowHandle, cx: &mut Context<Transfers>) {
    cx.default_global::<Told>().0.push(message);
}

#[cfg(test)]
#[derive(Default)]
pub(super) struct Told(pub Vec<[String; 2]>);

#[cfg(test)]
impl gpui::Global for Told {}
