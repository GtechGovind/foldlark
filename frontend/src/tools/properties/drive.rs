//! The first page of a whole drive: its space, and how well its disk is.

use backend_engine::properties::{Condition, DiskReport, Volume};
use gpui::{Context, IntoElement, div, prelude::*};

use super::{Properties, draw::fact};
use crate::ui::{
    text::{size, t, t_with},
    theme::colors,
};

/// What has arrived so far.
#[derive(Default)]
pub struct Known {
    /// `None` too when the drive cannot be read.
    pub volume: Option<Volume>,
    /// The answer can say that it is not a disk of this PC.
    pub disk: Option<Option<DiskReport>>,
}

impl Properties {
    pub(super) fn is_drive(&self) -> bool {
        self.facts.as_ref().is_some_and(|facts| facts.is_drive)
    }

    pub(super) fn drive_page(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let mut lines = vec![fact("properties.kind", t("properties.drive"), cx)];
        if let Some(Volume { file_system, space, .. }) = &self.drive.volume {
            let free =
                t_with("properties.drive.space.free", size(space.free)).replacen("{total}", &size(space.total), 1);
            lines.push(fact("properties.drive.space", free, cx));
            lines.push(fact("properties.drive.file_system", file_system.clone(), cx));
        }
        match self.drive.disk {
            None => lines.push(fact("properties.drive.health", t("properties.reading"), cx)),
            Some(None) => {}
            Some(Some(report)) => {
                let is_bad = matches!(report.condition, Condition::Problem | Condition::Failing);
                let health = fact("properties.drive.health", t(words(report.condition)), cx);
                lines.push(health.when(is_bad, |line| line.text_color(colors(cx).danger)));
                let used = report.used.map(|used| t_with("properties.drive.used.percent", used));
                lines.extend(used.map(|used| fact("properties.drive.used", used, cx)));
                let warmth = report.warmth.map(|warmth| t_with("properties.drive.warmth.degrees", warmth));
                lines.extend(warmth.map(|warmth| fact("properties.drive.warmth", warmth, cx)));
            }
        }
        div().children(lines)
    }
}

pub(super) fn words(condition: Condition) -> &'static str {
    match condition {
        Condition::Good => "properties.drive.health.good",
        Condition::TooHot => "properties.drive.health.too_hot",
        Condition::WornOut => "properties.drive.health.worn_out",
        Condition::Problem => "properties.drive.health.problem",
        Condition::Failing => "properties.drive.health.failing",
        Condition::Asleep => "properties.drive.health.asleep",
        Condition::NotReported => "properties.drive.health.not_reported",
    }
}
