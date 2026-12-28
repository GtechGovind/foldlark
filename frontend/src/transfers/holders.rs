//! Which app keeps a file busy, with a way to make it let go and to go on by itself afterwards.

use backend_core::items::ItemPath;
use backend_engine::operations::{Holder, LetGo, Reply};
use gpui::{Context, FontWeight, IntoElement, Role, Window, div, prelude::*, px};

use super::{
    Transfers, Work,
    confirm::{Step, Weight, ask_yes},
    words,
};
use crate::{
    app::Backend,
    ui::{
        controls::{component_icon, text_button},
        text::{t, t_with},
        theme::{colors, letters},
    },
};

/// More busy files than this are held by the same few apps.
const MOST_FILES: usize = 50;
/// Lines about apps. More would push the work itself away.
const MOST_APPS: usize = 3;

impl Work {
    /// The files that another app keeps busy, after the work has ended.
    fn busy_files(&self) -> Vec<ItemPath> {
        let busy = self.failures.iter().filter(|failure| failure.code == "in_use");
        busy.flat_map(|failure| [Some(&failure.path), failure.to.as_ref()])
            .flatten()
            .take(MOST_FILES)
            .cloned()
            .collect()
    }
}

impl Transfers {
    /// Finds out who holds the files that did not work, once the work has ended.
    pub(super) fn find_holders(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(files) = self.work(id).map(|work| work.busy_files()).filter(|files| !files.is_empty()) else { return };
        // Without an answer the line about the file says that some app has it.
        let Ok(job) = Backend::engine(cx).operations.holders(files) else { return };
        let finder = cx.spawn(async move |this, cx| {
            while let Some(holders) = job.next().await {
                // The window may be closed by now.
                let known = this.update(cx, |this, cx| {
                    cx.notify();
                    let Some(work) = this.work(id) else { return };
                    let is_free = holders.is_empty();
                    work.holders = holders;
                    if is_free && work.when_free {
                        this.go_on(id, cx);
                    }
                });
                if known.is_err() {
                    return;
                }
            }
        });
        if let Some(work) = self.work(id) {
            work.finder = Some(finder);
        }
    }

    /// Tries the failed items again.
    fn go_on(&mut self, id: usize, cx: &mut Context<Self>) {
        if let Some(task) = self.work(id).and_then(|work| work.again.clone()) {
            self.instead(id, (*task).clone(), cx);
        }
    }

    fn let_go(&mut self, holder: &Holder, how: LetGo, window: &mut Window, cx: &mut Context<Self>) {
        let job = Backend::engine(cx).operations.let_go(holder.clone(), how);
        let run = self.run.clone();
        let failed = move |window: &mut Window, cx: &mut gpui::App| {
            run(crate::app::Command::Tell("transfers.holder.stays"), window, cx);
        };
        let Ok(job) = job else { return failed(window, cx) };
        cx.spawn_in(window, async move |_, cx| {
            if job.next().await.is_some() {
                // The window may be closed by now.
                let _ = cx.update(|window, cx| failed(window, cx));
            }
        })
        .detach();
    }

    /// Ending an app loses what it had not saved, so that is asked first.
    fn ask_end(&mut self, holder: Holder, window: &mut Window, cx: &mut Context<Self>) {
        let step = Step {
            icon: "warning",
            title: t_with("transfers.holder.ask", &holder.name),
            meaning: t("transfers.holder.ask.why").into(),
            yes: t("transfers.holder.end"),
            weight: Weight::Danger,
        };
        let this = cx.weak_entity();
        ask_yes(
            step,
            move |reply, window, cx| {
                if reply == Reply::Yes {
                    // The window may be closing.
                    let _ = this.update(cx, |this, cx| this.let_go(&holder, LetGo::End, window, cx));
                }
            },
            window,
            cx,
        );
    }

    /// A line for each app, with what can be done about it.
    pub(super) fn draw_holders(&self, work: &Work, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        if work.job.is_some() || work.holders.is_empty() {
            return None;
        }
        let id = work.id;
        let colors = colors(cx);
        let lines = work.holders.iter().take(MOST_APPS).enumerate().map(|(at, holder)| {
            let title = t_with("transfers.holder", &holder.name);
            let (to_close, to_end) = (holder.clone(), holder.clone());
            div()
                .id(("transfers-holder", at))
                .role(Role::Group)
                .aria_label(title.clone())
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().flex_1().min_w_0().truncate().text_color(colors.text).child(title))
                .children(holder.can_close.then(|| {
                    text_button(("transfers-holder-close", at), t("transfers.holder.close"), false, cx)
                        .debug_selector(|| "transfers-holder-close".into())
                        .accessibility_label(format!("{}: {}", t("transfers.holder.close"), holder.name))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.let_go(&to_close, LetGo::Close, window, cx);
                        }))
                }))
                .children(holder.can_end.then(|| {
                    text_button(("transfers-holder-end", at), t("transfers.holder.end"), false, cx)
                        .debug_selector(|| "transfers-holder-end".into())
                        .accessibility_label(format!("{}: {}", t("transfers.holder.end"), holder.name))
                        .on_click(cx.listener(move |this, _, window, cx| this.ask_end(to_end.clone(), window, cx)))
                }))
        });
        let label = if work.when_free { "transfers.when_free.waits" } else { words::when_free(&work.task) };
        let wait = work.again.is_some().then(|| {
            text_button(("transfers-when-free", id), t(label), false, cx)
                .debug_selector(|| "transfers-when-free".into())
                .icon(component_icon(if work.when_free { "check" } else { "clock" }))
                .aria_selected(work.when_free)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(work) = this.work(id) {
                        work.when_free = !work.when_free;
                        cx.notify();
                    }
                }))
        });
        Some(
            div()
                .debug_selector(|| "transfers-holders".into())
                .flex()
                .flex_col()
                .gap(px(6.))
                .pt(px(8.))
                .text_size(letters(13., cx))
                .font_weight(FontWeight(520.))
                .children(lines)
                .children(wait.map(|wait| div().flex().child(wait))),
        )
    }
}
