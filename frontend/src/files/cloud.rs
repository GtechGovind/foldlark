//! In a folder of a cloud service, each file says whether it is here or only online.

use std::collections::HashMap;

use backend_core::navigation::Place;
use backend_engine::cloud::CloudState;
use gpui::{Context, IntoElement, SharedString, Styled, Task, px};

use super::{FolderView, draw::items::Frame};
use crate::{
    app::Backend,
    ui::{icons::icon, text::t},
};

/// What the services said about the items near the screen.
#[derive(Default)]
pub struct Clouds {
    states: HashMap<String, CloudState>,
    /// Follows files that are on their way. Dropping it ends the work.
    asking: Option<Task<()>>,
    /// Nobody keeps this folder in step, so it is not asked again.
    is_none: bool,
}

impl FolderView {
    pub(super) fn is_in_cloud(&self) -> bool {
        !self.clouds.states.is_empty()
    }

    /// Asks about the items near the screen, given by their places in the item list.
    pub(super) fn ask_clouds(&mut self, items: &[usize], cx: &mut Context<Self>) {
        let Place::Folder(folder) = &self.place else { return };
        if self.clouds.is_none || items.is_empty() {
            return;
        }
        let names: Vec<String> = items.iter().map(|&item| self.rows.items[item].name.clone()).collect();
        // Without a thread there are only no signs.
        let Ok(running) = Backend::engine(cx).cloud.states(folder.clone(), names) else { return };
        self.clouds.asking = Some(cx.spawn(async move |this, cx| {
            let mut is_first = true;
            while let Some(states) = running.next().await {
                let shown = this.update(cx, |this, cx| {
                    if is_first {
                        this.clouds.states.clear();
                    }
                    this.clouds.states.extend(states);
                    cx.notify();
                });
                if shown.is_err() {
                    return;
                }
                is_first = false;
            }
            // The pane may be closed by now.
            let _ = this.update(cx, |this, _| this.clouds.is_none |= is_first && !this.is_in_cloud());
        }));
    }

    /// Asks again after the user wished for something else.
    pub fn look_at_clouds(&mut self, cx: &mut Context<Self>) {
        self.pictures.rows_changed();
        cx.notify();
    }

    /// Where the file is. Items that no service was asked about yet have what their folder says.
    pub(super) fn cloud_of(&self, item: usize) -> Option<CloudState> {
        let item = &self.rows.items[item];
        let known = self.clouds.states.get(&item.name).copied();
        known.or_else(|| item.cloud_only.then_some(CloudState::OnlineOnly))
    }

    /// A small sign in the corner of the icon.
    pub(super) fn cloud_sign(&self, item: usize, size: f32, frame: &Frame) -> Option<impl IntoElement + use<>> {
        let state = self.cloud_of(item)?;
        let color = if state == CloudState::Failed { frame.colors.danger } else { frame.colors.muted };
        Some(icon(sign(state), px(size)).absolute().bottom_0().right_0().text_color(color))
    }

    /// What a screen reader says after the name of the item.
    pub(super) fn label(&self, item: usize, name: &SharedString) -> SharedString {
        match self.cloud_of(item) {
            Some(state) => format!("{name}, {}", t(words(state))).into(),
            None => name.clone(),
        }
    }
}

fn sign(state: CloudState) -> &'static str {
    match state {
        CloudState::OnlineOnly => "cloud",
        CloudState::OnThisPc => "check",
        CloudState::AlwaysKept => "pin",
        CloudState::Syncing => "refresh",
        CloudState::Failed => "warning",
    }
}

fn words(state: CloudState) -> &'static str {
    match state {
        CloudState::OnlineOnly => "files.cloud.online",
        CloudState::OnThisPc => "files.cloud.here",
        CloudState::AlwaysKept => "files.cloud.kept",
        CloudState::Syncing => "files.cloud.syncing",
        CloudState::Failed => "files.cloud.failed",
    }
}

#[cfg(test)]
#[path = "../../tests/unit/files/cloud.rs"]
mod tests;
