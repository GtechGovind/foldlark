//! Fetches files of our releases. It never says anything about the user, not even which version they have.

mod save;
mod web;

use std::io;

use plugin_api::{
    Reply, serve,
    updates::{UpdateAnswer, UpdateQuestion},
};

pub use web::Server;

/// Where the releases of the app are.
pub const GITHUB: Server =
    Server { host: "github.com", port: 443, is_secure: true, releases: "/GtechGovind/foldlark/releases" };

/// The file that says which version is the newest is only a few lines.
const MOST_TEXT: u64 = 4096;

/// Answers the app until it is gone. Tests give a server of their own.
pub fn run(server: &'static Server) -> io::Result<()> {
    serve("updater", move |question, reply| answer(server, question, reply))
}

fn answer(server: &'static Server, question: UpdateQuestion, reply: &Reply) -> Result<UpdateAnswer, &'static str> {
    let is_stopped = || reply.is_cancelled();
    match question {
        UpdateQuestion::Look { file } => {
            let mut text = Vec::new();
            let path = format!("{}/latest/download/{}", server.releases, name(&file)?);
            for piece in web::get(server, path, &is_stopped)? {
                text.extend(piece?);
                if text.len() as u64 > MOST_TEXT {
                    return Err("too_big");
                }
            }
            String::from_utf8(text).map_err(|_| "not_text")
        }
        UpdateQuestion::Download { version, file, bytes, to } => {
            let path = format!("{}/download/v{}/{}", server.releases, name(&version)?, name(&file)?);
            save::save(web::get(server, path, &is_stopped)?, bytes, &to, &mut |done| _ = reply.part(&done))?;
            Ok(UpdateAnswer::new())
        }
    }
}

/// Only plain names become part of an address.
fn name(name: &str) -> Result<&str, &'static str> {
    let is_plain = |sign: char| sign.is_ascii_alphanumeric() || ".-".contains(sign);
    if !name.is_empty() && !name.starts_with('.') && name.chars().all(is_plain) { Ok(name) } else { Err("bad_name") }
}

#[cfg(test)]
#[path = "../tests/unit/lib.rs"]
mod tests;
