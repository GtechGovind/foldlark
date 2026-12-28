//! A small FTP server in the test itself, on the list of an engine of its own. The real plugin speaks with it.

#[path = "../../../../../plugins/remote/tests/remote/ftp_server.rs"]
mod ftp_server;
#[path = "../../../../../plugins/remote/tests/remote/shared.rs"]
mod shared;

use std::{path::PathBuf, sync::atomic::Ordering::SeqCst};

use backend_core::navigation::remote_path;
use plugin_api::Plugin;

pub use self::{
    ftp_server::FtpServer,
    shared::{Folder, SECRET, Secret, USER},
};
use super::{Remote, Server, ServerKind};
use crate::{Shared, settings::SettingsStore};

pub struct SmallServer {
    pub ftp: FtpServer,
    pub remote: Remote,
    pub settings: SettingsStore,
    pub server: Server,
    /// For the files and the data of the app.
    pub here: Folder,
    secret: Option<Secret>,
}

impl SmallServer {
    pub fn new(name: &str) -> Self {
        let (ftp, here) = (FtpServer::new(false), Folder::new());
        let server = Server {
            name: name.into(),
            kind: ServerKind::Ftp,
            host: "127.0.0.1".into(),
            port: Some(ftp.port),
            user: USER.into(),
            ..Server::default()
        };
        // Programs lie in a folder around that of the tests.
        let own = std::env::current_exe().unwrap();
        let program = own.ancestors().map(|above| above.join("foldlark-remote.exe")).find(|program| program.exists());
        let program = program.expect("build it first: cargo build -p plugin-remote");
        let shared = Shared::new(&here.0.join("data"));
        let settings = SettingsStore::new(&shared);
        settings.try_out(|settings| settings.servers.push(server.clone()));
        let remote = Remote::with_plugin(&shared, &settings, Plugin::at(program, vec![here.0.join("data").into()]));
        let secret = Some(Secret::new(&server, SECRET));
        Self { ftp, remote, settings, server, here, secret }
    }

    /// Where `inside` is, such as "folder/file".
    pub fn path(&self, inside: &str) -> PathBuf {
        remote_path(&self.server.name, inside)
    }

    pub fn forget_password(&mut self) {
        self.secret = None;
    }

    pub fn logins(&self) -> u32 {
        self.ftp.state.logins.load(SeqCst)
    }
}
