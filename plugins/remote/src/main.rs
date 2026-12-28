#![windows_subsystem = "windows"]
//! Answers the app. See the library beside this file.

use std::io;

fn main() -> io::Result<()> {
    // `ssh.exe` starts this program too, to ask for a password.
    if let Some(answered) = plugin_remote::askpass::run() {
        return answered;
    }
    plugin_api::serve("remote", |question, reply| {
        plugin_remote::answer(&question, &|part| reply.part(&part), &|| reply.is_cancelled())
    })
}
