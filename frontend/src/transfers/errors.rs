//! What the error codes of the engine mean, in plain words.

use crate::ui::{servers::server_problem, text::t};

pub(super) const ERRORS: [&str; 84] = [
    "transfers.error.access_denied",
    "transfers.error.already_exists",
    "transfers.error.archive_cannot_lock",
    "transfers.error.archive_damaged",
    "transfers.error.archive_device_name",
    "transfers.error.archive_disc_only",
    "transfers.error.archive_link",
    "transfers.error.archive_name_twice",
    "transfers.error.archive_no_library",
    "transfers.error.archive_not_made",
    "transfers.error.archive_other_lock",
    "transfers.error.archive_part_missing",
    "transfers.error.archive_password",
    "transfers.error.archive_read_only",
    "transfers.error.archive_special",
    "transfers.error.archive_too_deep",
    "transfers.error.archive_too_large",
    "transfers.error.archive_too_many",
    "transfers.error.archive_unknown",
    "transfers.error.archive_unsafe_name",
    "transfers.error.archive_wrong_password",
    "transfers.error.bad_name",
    "transfers.error.blocked",
    "transfers.error.cancelled",
    "transfers.error.changed",
    "transfers.error.cloud_only",
    "transfers.error.cloud_unavailable",
    "transfers.error.cut_off",
    "transfers.error.damaged",
    "transfers.error.damaged_picture",
    "transfers.error.deleted_for_good",
    "transfers.error.disk_full",
    "transfers.error.drive_gone",
    "transfers.error.empty_name",
    "transfers.error.ends_with_dot_or_space",
    "transfers.error.failed",
    "transfers.error.file_too_large",
    "transfers.error.folder_missing",
    "transfers.error.forbidden_character",
    "transfers.error.has_links",
    "transfers.error.has_other_names",
    "transfers.error.in_archive",
    "transfers.error.in_use",
    "transfers.error.into_itself",
    "transfers.error.kept_both",
    "transfers.error.many_pictures",
    "transfers.error.leaves_folder",
    "transfers.error.missing",
    "transfers.error.name_taken",
    "transfers.error.name_too_long",
    "transfers.error.names_clash",
    "transfers.error.no_codec",
    "transfers.error.no_recycle_bin",
    "transfers.error.not_a_file",
    "transfers.error.not_a_part",
    "transfers.error.not_found",
    "transfers.error.not_kept",
    "transfers.error.not_local",
    "transfers.error.not_same",
    "transfers.error.not_settled",
    "transfers.error.not_supported",
    "transfers.error.part_missing",
    "transfers.error.parts_exist",
    "transfers.error.path_too_long",
    "transfers.error.plugin_broken",
    "transfers.error.plugin_gave_up",
    "transfers.error.plugin_missing",
    "transfers.error.plugin_other_version",
    "transfers.error.plugin_too_slow",
    "transfers.error.read_failed",
    "transfers.error.read_only",
    "transfers.error.read_only_drive",
    "transfers.error.reserved_name",
    "transfers.error.rights_left",
    "transfers.error.several_archives",
    "transfers.error.several_names",
    "transfers.error.too_large",
    "transfers.error.too_many",
    "transfers.error.too_many_parts",
    "transfers.error.too_new",
    "transfers.error.verify_failed",
    "transfers.error.too_small",
    "transfers.error.windows_folder",
    "transfers.error.wrong_checksum",
];

/// What a code of the engine means.
pub fn error(code: &str) -> &'static str {
    if let Some(problem) = server_problem(code) {
        return problem;
    }
    let is_it = |key: &&&str| key.strip_prefix("transfers.error.") == Some(code);
    t(ERRORS.iter().find(is_it).copied().unwrap_or("transfers.error.failed"))
}

/// Whether the reason is about an archive or the part of the app that reads them.
pub fn is_about_archives(code: &str) -> bool {
    code.starts_with("archive_") || code.starts_with("plugin_")
}
