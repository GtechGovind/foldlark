use super::*;

#[test]
fn only_known_questions_get_an_answer() {
    let secret = || Some("secret".to_owned());
    let ask = |question: &str| answer(question, Some("SHA256:abc".into()), &secret);
    let unknown = "The authenticity of host 'a' can't be established.\nED25519 key fingerprint is SHA256:other.\n\
                   Are you sure you want to continue connecting (yes/no/[fingerprint])? ";
    assert_eq!(ask(unknown).as_deref(), Some("SHA256:abc"));
    assert_eq!(answer(unknown, None, &secret), None);
    assert_eq!(ask("Please type 'yes', 'no' or the fingerprint: ").as_deref(), Some("no"));
    assert_eq!(ask("me@host's password: ").as_deref(), Some("secret"));
    assert_eq!(ask("Enter passphrase for key 'C:\\key': ").as_deref(), Some("secret"));
    assert_eq!(ask("Verification code: "), None);
}
