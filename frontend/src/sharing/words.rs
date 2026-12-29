//! What the panel says.

use std::path::PathBuf;

use backend_engine::sharing::{Device, Kind, Met, Request, Step};

use super::work::{State, What, Work};
use crate::ui::text::{counted, file_name, number, size, t, t_with, t_with_both};

/// The place for Windows' own sharing in the list. It is always there, also when no PC was found.
pub fn windows_device() -> Device {
    Device { id: String::new(), name: t("sharing.windows").into(), kind: Kind::Windows, known: None }
}

pub fn device_name(device: &Device) -> String {
    name(&device.name, device.kind)
}

/// Some devices do not say what they are called.
fn name(name: &str, kind: Kind) -> String {
    if !name.is_empty() {
        return name.into();
    }
    t(match kind {
        Kind::Phone => "sharing.phone",
        Kind::Tablet => "sharing.tablet",
        Kind::Computer | Kind::Windows => "sharing.computer",
        Kind::Other => "sharing.device",
    })
    .into()
}

/// The phone that opened the page.
pub fn phone(by: &str) -> String {
    name(by, Kind::Phone)
}

pub fn device_icon(kind: Kind) -> &'static str {
    match kind {
        Kind::Phone | Kind::Tablet => "phone",
        Kind::Computer | Kind::Windows => "monitor",
        Kind::Other => "share",
    }
}

/// Such as "photo.jpg" or "3 items".
pub fn items(items: &[PathBuf]) -> String {
    match items {
        [one] => file_name(one),
        many => t_with("sharing.items", number(many.len())),
    }
}

fn files(count: u64) -> String {
    counted(count as usize, "sharing.one_file", "sharing.files")
}

pub fn moved(done: u64, total: u64) -> String {
    t_with_both("sharing.moved", size(done), size(total))
}

/// The names, how big it is, and the code of a request.
fn asked(request: &Request) -> String {
    let mut names = request.names.join(", ");
    if request.count > request.names.len() as u64 {
        names += "…";
    }
    let mut lines = vec![names, size(request.bytes)];
    if let Met::Known(_) = request.met {
        lines.push(t("sharing.known").into());
    } else if !request.code.is_empty() {
        lines.push(t_with("sharing.same_code", &request.code));
    }
    lines.retain(|line| !line.is_empty());
    lines.join(" · ")
}

/// The device that sends or receives.
pub fn other_side(work: &Work) -> String {
    match &work.what {
        What::Send { device, .. } => device_name(device),
        What::Receive { request, .. } => name(&request.from, request.kind),
    }
}

/// What it does now, and a longer line about it.
pub fn told(work: &Work) -> (String, String) {
    let (with, sends) = (other_side(work), matches!(work.what, What::Send { .. }));
    let title = |key| t_with(key, &with);
    match (&work.state, &work.what) {
        (State::Asking, What::Receive { request, .. }) => {
            (t_with_both("sharing.asks", &with, files(request.count)), asked(request))
        }
        (State::Asking, What::Send { .. }) => (title("sharing.connecting"), String::new()),
        (State::Running(Step::Waiting { code, .. }), _) if code.is_empty() => {
            (title("sharing.connecting"), String::new())
        }
        (State::Running(Step::Waiting { met: Met::Known(_), .. }), _) => {
            (title("sharing.waiting"), t("sharing.waiting.known").into())
        }
        (State::Running(Step::Waiting { code, .. }), _) => {
            (title("sharing.waiting"), t_with("sharing.waiting.why", code))
        }
        (State::Running(Step::Moving { done, total }), _) => {
            (title(if sends { "sharing.sending_to" } else { "sharing.receiving" }), moved(*done, *total))
        }
        (State::Running(Step::Done { .. }), What::Send { items: sent, .. }) => (title("sharing.sent_to"), items(sent)),
        (State::Running(Step::Done { files: count, .. }), _) => {
            (t_with_both("sharing.received", &with, files(*count)), t("sharing.in_downloads").into())
        }
        (State::Running(Step::Failed(code)), _) => {
            (title(if sends { "sharing.not_sent_to" } else { "sharing.not_received" }), problem(code).into())
        }
    }
}

/// About remembering the device, below the line of a transfer.
pub fn remembering(work: &Work) -> Option<String> {
    match work.to_remember() {
        Some(_) => Some(t_with("sharing.remember.why", &work.code)),
        None => work.is_remembered.then(|| t("sharing.remembered").into()),
    }
}

/// Why something did not work, and what helps.
pub fn problem(code: &str) -> &'static str {
    t(match code {
        "no_network" => "sharing.problem.no_network",
        "no_bluetooth" => "sharing.problem.no_bluetooth",
        "not_visible" | "no_search" => "sharing.problem.not_visible",
        "no_windows_sharing" => "sharing.problem.no_windows_sharing",
        "not_reachable" | "handshake_failed" | "not_supported_there" => "sharing.problem.not_reachable",
        "refused" => "sharing.problem.refused",
        "no_answer" => "sharing.problem.no_answer",
        "cancelled" | "stopped" => "sharing.problem.cancelled",
        "cancelled_there" => "sharing.problem.cancelled_there",
        "can_go_on" => "sharing.problem.can_go_on",
        "connection_lost" => "sharing.problem.connection_lost",
        "damaged" | "crypto_failed" => "sharing.problem.damaged",
        "disk_full" => "sharing.problem.disk_full",
        "disk_full_there" => "sharing.problem.disk_full_there",
        "too_many" => "sharing.problem.too_many",
        "name_too_long" => "sharing.problem.name_too_long",
        "not_found" => "sharing.problem.not_found",
        "file_changed" => "sharing.problem.file_changed",
        "access_denied" | "in_use" => "sharing.problem.access_denied",
        "cloud_only" => "sharing.problem.cloud_only",
        "folder_locked" | "folder_missing" | "write_failed" => "sharing.problem.no_place",
        "plugin_missing" | "plugin_other_version" => "sharing.problem.plugin_missing",
        "plugin_gave_up" => "sharing.problem.plugin_gave_up",
        "plugin_broken" | "plugin_too_slow" => "sharing.problem.plugin_broken",
        _ => "sharing.problem.failed",
    })
}
