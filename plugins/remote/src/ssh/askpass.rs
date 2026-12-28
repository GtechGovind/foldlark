//! `ssh.exe` starts this same program when it wants to ask the user something. The answer is a password from
//! Windows' own store, so it is never in a command line, a file or an environment that others can read.

use std::{
    env,
    io::{self, Write},
};

use backend_system::security::secrets;

/// The name of the entry in the store.
pub const SECRET: &str = "UNDOFOLD_SECRET";
/// The key that the server must have.
pub const IDENTITY: &str = "UNDOFOLD_IDENTITY";

/// Answers when we were started for this. `None` when we were not.
pub fn run() -> Option<io::Result<()>> {
    let secret = env::var(SECRET).ok()?;
    let question = env::args().nth(1).unwrap_or_default();
    Some(
        answer(&question, env::var(IDENTITY).ok(), &|| secrets::read(&secret).ok().flatten())
            .map_or_else(|| Err(io::ErrorKind::NotFound.into()), |answer| writeln!(io::stdout(), "{answer}")),
    )
}

/// `None` gives no answer, and then the sign-in ends.
fn answer(question: &str, identity: Option<String>, secret: &dyn Fn() -> Option<String>) -> Option<String> {
    let small = question.to_lowercase();
    if small.contains("continue connecting") {
        // `ssh.exe` compares it with the key that the server showed.
        return identity;
    }
    // It was another key, so it asks once more.
    if small.contains("fingerprint") {
        return Some("no".into());
    }
    // Anything else, such as a code from a phone, is not ours to answer.
    if small.contains("passw") || small.contains("passphrase") { secret() } else { None }
}

#[cfg(test)]
#[path = "../../tests/unit/ssh/askpass.rs"]
mod tests;
