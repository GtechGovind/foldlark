use super::*;

fn heard(lines: &[&str]) -> Heard {
    let mut heard = Heard::default();
    lines.iter().for_each(|line| heard.line(line));
    heard
}

#[test]
fn what_the_program_says_has_a_meaning() {
    let fine = heard(&["debug1: Server host key: ssh-ed25519 SHA256:abc\r\n", "debug1: something timed out"]);
    assert_eq!((fine.identity.as_deref(), fine.problem()), (Some("ssh-ed25519 SHA256:abc"), GONE));
    assert_eq!(heard(&["Host key verification failed."]).problem(), IDENTITY_CHANGED);
    assert_eq!(heard(&["me@host: Permission denied (password).", "Connection closed"]).problem(), WRONG_PASSWORD);
    assert_eq!(heard(&["ssh: Could not resolve hostname x: No such host"]).problem(), "unknown_host");
    // The first question is about the server itself.
    let asked = "debug1: read_passphrase: requested to askpass";
    assert!(!heard(&[asked]).wanted_secret && heard(&[asked, asked]).wanted_secret);
}
