//! Work in the queue: it can stand still, go on, and go before the others.

use gpui::{Context, prelude::*};
use gpui_component::button::Button;

use super::{Transfers, Work, parts::small_button};
use crate::ui::text::t;

impl Transfers {
    /// Lets running work stand still, or go on.
    pub(super) fn pause(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(work) = self.work(id) else { return };
        if let Some(job) = &work.job {
            work.paused = !work.paused;
            job.pause(work.paused);
            cx.notify();
        }
    }

    /// Puts waiting work in front of the other work that waits.
    pub(super) fn go_first(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(at) = self.works.iter().position(|work| work.id == id) else { return };
        let Some(job) = &self.works[at].job else { return };
        job.go_first();
        // The panel shows the order too.
        let first = self.works.iter().position(|work| work.waiting).unwrap_or(at);
        self.works[first..=at].rotate_right(1);
        cx.notify();
    }

    /// The buttons for work that has not ended.
    pub(super) fn draw_queue(&self, work: &Work, title: &str, cx: &Context<Self>) -> Vec<Button> {
        if work.job.is_none() || work.stopping {
            return Vec::new();
        }
        let id = work.id;
        let others_wait = self.works.iter().take_while(|other| other.id != id).any(|other| other.waiting);
        let first = (work.waiting && others_wait).then(|| {
            small_button(("transfers-first", id), "up", format!("{}: {title}", t("transfers.go_first")))
                .debug_selector(|| "transfers-first".into())
                .on_click(cx.listener(move |this, _, _, cx| this.go_first(id, cx)))
        });
        let (sign, name) = if work.paused { ("play", "transfers.resume") } else { ("pause", "transfers.pause") };
        let pause = small_button(("transfers-pause", id), sign, format!("{}: {title}", t(name)))
            .debug_selector(|| "transfers-pause".into())
            .on_click(cx.listener(move |this, _, _, cx| this.pause(id, cx)));
        first.into_iter().chain([pause]).collect()
    }

    /// Shows what the last run of the app did not finish. Nothing goes on without the user.
    pub(super) fn show_cut_off(&mut self, tasks: Vec<backend_engine::operations::Task>) {
        for task in tasks {
            self.works.push(Work::cut_off(self.next_id, task));
            self.next_id += 1;
            self.panel = self.panel.told();
        }
    }
}
