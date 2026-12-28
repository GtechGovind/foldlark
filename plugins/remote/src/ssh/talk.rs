//! Starts `ssh.exe` and understands what it says.

use std::{
    io::{BufRead, BufReader, Read},
    os::windows::process::CommandExt,
    process::{Child, ChildStderr, Command, Stdio},
    thread::{self, JoinHandle},
};

use backend_core::{
    logs::ledger::{self, Connection, Purpose},
    settings::Server,
};
use backend_system::shell::system_folder;
use plugin_api::remote::codes::{NO_SSH, WRONG_PASSWORD};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

use super::{IDENTITY_CHANGED, askpass};
use crate::session::{FAILED, GONE, Problem};

/// `ssh.exe` says far less. More is not kept.
const MOST: u64 = 256 * 1024;

/// What must be true about the server before anything is sent to it.
pub enum Check<'a> {
    /// We only want to know who it is.
    Unknown,
    Is(&'a str),
}

/// Nothing from the user's own settings for SSH counts here, because these may start programs, trust servers or
/// open ways through this PC.
const ALWAYS: [&str; 22] = [
    "ControlMaster=no",
    "ControlPath=none",
    "ProxyCommand=none",
    "PermitLocalCommand=no",
    "ClearAllForwardings=yes",
    "ForwardAgent=no",
    "ForwardX11=no",
    "Tunnel=no",
    "EscapeChar=none",
    "GlobalKnownHostsFile=none",
    // With "none" it would not ask, but fail. Windows' ssh.exe takes this for "NUL".
    "UserKnownHostsFile=/dev/null",
    "UpdateHostKeys=no",
    "VerifyHostKeyDNS=no",
    "CheckHostIP=no",
    "AddKeysToAgent=no",
    "GSSAPIAuthentication=no",
    "HostbasedAuthentication=no",
    "NumberOfPasswordPrompts=1",
    "ConnectTimeout=15",
    "ServerAliveInterval=15",
    "ServerAliveCountMax=2",
    // It then says which key the server showed.
    "LogLevel=DEBUG1",
];

pub fn start(server: &Server, check: Check) -> Result<(Child, Told, Connection), Problem> {
    let program = system_folder().join(r"OpenSSH\ssh.exe");
    if !program.is_file() {
        return Err(NO_SSH);
    }
    let own = std::env::current_exe().map_err(|_| FAILED)?;
    let mut ssh = Command::new(program);
    ssh.args(["-F", "none", "-T", "-p", &server.port().to_string(), "-l", &server.user]);
    ssh.args(ALWAYS.iter().flat_map(|option| ["-o", option]));
    match &server.key {
        Some(key) => {
            // A percent sign or a backslash would stand for something else.
            let key = key.to_string_lossy().replace('%', "%%").replace('\\', "/");
            ssh.args(["-o", "IdentitiesOnly=yes", "-o", "PreferredAuthentications=publickey"]);
            ssh.args(["-o", &format!("IdentityFile=\"{key}\"")]);
        }
        None => {
            ssh.args(["-o", "PubkeyAuthentication=no", "-o", "IdentityFile=none"]);
            ssh.args(["-o", "PreferredAuthentications=password,keyboard-interactive"]);
        }
    }
    ssh.env("SSH_ASKPASS", own).env("SSH_ASKPASS_REQUIRE", "force").env(askpass::SECRET, server.secret());
    match check {
        // It stops at a server that it does not know, and it knows none.
        Check::Unknown => _ = ssh.args(["-o", "StrictHostKeyChecking=yes"]),
        Check::Is(identity) => {
            let (kind, print) = identity.split_once(' ').ok_or(IDENTITY_CHANGED)?;
            // One server has several keys. It must show the one that the user said yes to.
            let kinds = if kind == "ssh-rsa" { "rsa-sha2-512,rsa-sha2-256" } else { kind };
            // It then asks, and our answer is not "yes" but this very key.
            ssh.args(["-o", "StrictHostKeyChecking=ask", "-o", &format!("HostKeyAlgorithms={kinds}")]);
            ssh.env(askpass::IDENTITY, print);
        }
    }
    ssh.args(["-s", "--", &server.host, "sftp"]);
    ssh.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(CREATE_NO_WINDOW.0);
    let line = ledger::connect(&server.host, Purpose::RemoteFiles);
    let mut child = ssh.spawn().map_err(|_| NO_SSH)?;
    let words = child.stderr.take().ok_or(FAILED)?;
    let told = thread::Builder::new().name("ssh words".into()).spawn(move || Heard::read(words));
    Ok((child, Told(told.map_err(|_| FAILED)?), line))
}

/// What the program says until it ends.
pub struct Told(JoinHandle<Heard>);

impl Told {
    pub fn wait(self) -> Heard {
        self.0.join().unwrap_or_default()
    }
}

#[derive(Default)]
pub struct Heard {
    /// The kind of the server's key and what it looks like.
    pub identity: Option<String>,
    /// It asked for a password, or for what unlocks the key.
    pub wanted_secret: bool,
    /// The first question is always whether this is the right server.
    was_asked: bool,
    problem: Option<Problem>,
}

impl Heard {
    fn read(words: ChildStderr) -> Self {
        let mut heard = Self::default();
        let mut words = BufReader::new(words.take(MOST));
        let mut line = Vec::new();
        while matches!(words.read_until(b'\n', &mut line), Ok(1..)) {
            heard.line(&String::from_utf8_lossy(&line));
            line.clear();
        }
        // Nobody else reads the rest, and the program must not wait for that.
        let _ = std::io::copy(&mut words.into_inner().into_inner(), &mut std::io::sink());
        heard
    }

    pub(super) fn line(&mut self, line: &str) {
        let line = line.trim();
        if let Some((_, shown)) = line.split_once("Server host key: ") {
            self.identity = Some(shown.to_owned());
        }
        if line.contains("requested to askpass") {
            self.wanted_secret = self.was_asked;
            self.was_asked = true;
        }
        const MEANINGS: [(&str, Problem); 12] = [
            ("Host key verification failed", IDENTITY_CHANGED),
            ("no matching host key type", IDENTITY_CHANGED),
            ("Permission denied", WRONG_PASSWORD),
            ("Too many authentication failures", WRONG_PASSWORD),
            ("Could not resolve hostname", "unknown_host"),
            ("Connection refused", "refused"),
            ("timed out", GONE),
            ("Connection closed", GONE),
            ("Connection reset", GONE),
            ("Network is unreachable", GONE),
            ("subsystem request failed", "no_sftp"),
            ("Unable to negotiate", "too_old"),
        ];
        // What a server sends as its greeting comes here too, so only the first meaning counts, and a wrong one
        // changes no more than the words that the user reads.
        let is_greeting = line.starts_with("debug1");
        let meaning = MEANINGS.iter().find(|(words, _)| !is_greeting && line.contains(words));
        self.problem = self.problem.or(meaning.map(|(_, problem)| *problem));
    }

    pub fn problem(&self) -> Problem {
        self.problem.unwrap_or(GONE)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/ssh/talk.rs"]
mod tests;
