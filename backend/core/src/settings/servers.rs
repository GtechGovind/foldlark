//! Servers that the user added. What is secret is not here, but in Windows' own store.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Server {
    /// What the user calls it. No two are the same, because it is a part of paths.
    pub name: String,
    pub kind: ServerKind,
    pub host: String,
    /// `None` for the usual one.
    pub port: Option<u16>,
    /// The name of the account, or for S3 the access key. Empty for nobody in particular.
    pub user: String,
    /// The folder that opens, or for S3 the bucket. Empty for where the server begins.
    pub folder: String,
    /// The file of a private key for SFTP. The file stays where it is.
    pub key: Option<PathBuf>,
    /// WebDAV and S3 without HTTPS, which everybody on the way can read.
    pub is_plain: bool,
    /// For S3, such as "eu-central-1".
    pub region: String,
    /// How the SFTP server proved who it is when the user said yes to it.
    pub identity: Option<String>,
    /// The private window that alone has the password, under a name of its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only_in: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerKind {
    #[default]
    Sftp,
    Ftp,
    WebDav,
    S3,
}

impl Server {
    /// Whether somebody on the way can read files and the password.
    pub fn is_private(&self) -> bool {
        match self.kind {
            ServerKind::Sftp => true,
            ServerKind::Ftp => false,
            ServerKind::WebDav | ServerKind::S3 => !self.is_plain,
        }
    }

    pub fn port(&self) -> u16 {
        self.port.unwrap_or(match (self.kind, self.is_plain) {
            (ServerKind::Sftp, _) => 22,
            (ServerKind::Ftp, _) => 21,
            (_, false) => 443,
            (_, true) => 80,
        })
    }

    /// Its entry in Windows' store of passwords. The account belongs to it, so that a password never goes to
    /// another server.
    pub fn secret(&self) -> String {
        let kind = match self.kind {
            ServerKind::Sftp => "sftp",
            ServerKind::Ftp => "ftp",
            ServerKind::WebDav => "webdav",
            ServerKind::S3 => "s3",
        };
        let window = self.only_in.as_ref().map(|window| format!("{window}:")).unwrap_or_default();
        format!("{window}Undofold:{kind}://{}@{}:{}", self.user, self.host.to_lowercase(), self.port())
    }

    /// Whether this can be asked at all. What comes from here ends up in requests, so nothing may hide in it.
    pub fn is_usable(&self) -> bool {
        let is_clean = |text: &str| !text.chars().any(char::is_control);
        let is_host = !self.host.is_empty()
            && !self.host.starts_with('-')
            && self.host.chars().all(|letter| letter.is_alphanumeric() || "-._:[]%".contains(letter));
        is_host
            && !self.user.starts_with('-')
            && [&self.user, &self.folder, &self.region].into_iter().all(|text| is_clean(text))
            && (self.kind != ServerKind::Sftp || !self.user.is_empty())
    }
}
