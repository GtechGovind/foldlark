//! What the codes about servers mean. Lists of files, the panel of copies and the dialogs all say the same.

use super::text::t;

const PROBLEMS: [&str; 35] = [
    "servers.error.archived",
    "servers.error.bad_address",
    "servers.error.changed_meanwhile",
    "servers.error.connection_lost",
    "servers.error.folder_changed",
    "servers.error.identity_changed",
    "servers.error.key_refused",
    "servers.error.link_left_out",
    "servers.error.moved",
    "servers.error.needs_password",
    "servers.error.no_key_file",
    "servers.error.no_remote_part",
    "servers.error.no_sftp",
    "servers.error.no_ssh",
    "servers.error.no_user",
    "servers.error.not_supported",
    "servers.error.not_trusted",
    "servers.error.only_in_buckets",
    "servers.error.other_protocol",
    "servers.error.password_not_forgotten",
    "servers.error.password_not_saved",
    "servers.error.proxy",
    "servers.error.refused",
    "servers.error.remote_part_ended",
    "servers.error.server_name",
    "servers.error.server_name_taken",
    "servers.error.too_large",
    "servers.error.too_many",
    "servers.error.too_old",
    "servers.error.unknown_host",
    "servers.error.unknown_identity",
    "servers.error.unknown_server",
    "servers.error.wrong_clock",
    "servers.error.wrong_password",
    "servers.error.wrong_region",
];

/// `None` for a code that is not about servers.
pub fn server_problem(code: &str) -> Option<&'static str> {
    PROBLEMS.iter().find(|key| key.strip_prefix("servers.error.") == Some(code)).map(|key| t(key))
}

#[cfg(test)]
#[path = "../../tests/unit/ui/servers.rs"]
mod tests;
