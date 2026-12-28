//! New downloads on Home: where each came from, and one click to put it in its folder.

use std::{rc::Rc, time::SystemTime};

use backend_core::items::ItemKind;
use backend_engine::shelf::Download;
use gpui::{
    ClickEvent, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px, relative,
};

use super::{HomeView, menu::Target, parts::press, words};
use crate::{
    app::{Backend, Command, FileWork},
    files::file_icon,
    ui::{
        controls::text_button,
        text::{size, t, t_with},
        theme::colors,
        touch,
    },
};

impl HomeView {
    pub(super) fn follow_downloads(&mut self, cx: &mut Context<Self>) {
        if !self.parts.downloads {
            (self.downloads, self.downloads_task) = (Vec::new(), None);
            return;
        }
        if self.downloads_task.is_some() {
            return;
        }
        // Without a thread the page has no downloads, and tells that it could not start its other work.
        let Ok(running) = self.engine.downloads() else { return };
        self.downloads_task = Some(cx.spawn(async move |this, cx| {
            while let Some(downloads) = running.next().await {
                if this.update(cx, |this, cx| this.show_downloads(downloads, cx)).is_err() {
                    return;
                }
            }
        }));
    }

    pub(super) fn show_downloads(&mut self, downloads: Vec<Download>, cx: &mut Context<Self>) {
        self.downloads = downloads.into_iter().map(Rc::new).collect();
        cx.notify();
    }

    pub(super) fn draw_download(
        &self,
        download: &Rc<Download>,
        place: usize,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let (colors, about) = (colors(cx), about(download, SystemTime::now(), cx));
        let label = format!("{}, {about}", download.name);
        let opened = download.clone();
        let line = press(("home-download", place), label, Target::Download(download.clone()), cx, |line| {
            line.flex_1()
                .h(px(touch::target(48.)))
                .gap(px(14.))
                .rounded(px(10.))
                .hover(move |line| line.bg(colors.raised))
                .child(file_icon(std::path::Path::new(&download.name), 30., cx))
                .child(
                    div()
                        .max_w(relative(0.7))
                        .min_w(px(80.))
                        .truncate()
                        .font_weight(FontWeight(540.))
                        .child(SharedString::from(&download.name)),
                )
                .child(div().flex_1().min_w_0().truncate().text_color(colors.muted).child(about))
                .on_click(cx.listener(move |view, _: &ClickEvent, window, cx| {
                    match opened.is_running {
                        // Half a file cannot be opened.
                        true => view.send(Command::Reveal(opened.path.clone()), window, cx),
                        false => view.open(&opened.path, ItemKind::File, window, cx),
                    }
                }))
        });
        let filed = download.clone();
        let file_away = filing(download).map(|label| {
            text_button(("home-file-away", place), label, false, cx)
                .on_click(cx.listener(move |view, _, window, cx| view.file_away(&filed, window, cx)))
        });
        div().w_full().flex().items_center().gap(px(10.)).child(line).children(file_away)
    }

    /// Moves it like any other file, so it can be undone and a file of the same name is asked about.
    pub(super) fn file_away(&self, download: &Download, window: &mut gpui::Window, cx: &mut Context<Self>) {
        if let Some(to) = download.to.clone() {
            let work = FileWork::Move { items: vec![download.path.clone()], to };
            self.send(Command::Work(work), window, cx);
        }
    }
}

/// Such as "Move to Pictures". `None` when there is no folder for it.
pub(super) fn filing(download: &Download) -> Option<SharedString> {
    Some(t_with("home.download.move", words::name(download.to.as_deref()?)).into())
}

/// Such as "example.com, 12 min ago", or only the time when nobody knows the site.
fn about(download: &Download, now: SystemTime, cx: &gpui::App) -> SharedString {
    if download.is_running {
        return t_with("home.download.running", size(download.size)).into();
    }
    let when = words::when(Some(download.came), now, Backend::engine(cx).files.clock_offset());
    match &download.site {
        Some(site) => t("home.line").replacen("{}", site, 1).replacen("{}", &when, 1).into(),
        None => when,
    }
}
