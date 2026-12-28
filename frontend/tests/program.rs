//! Looks at the finished program, without starting it.

/// Only the terminal and single file jobs may ask for more rights, each in a program of its own.
#[test]
fn it_never_asks_to_run_as_administrator() {
    let program = std::fs::read(env!("CARGO_BIN_EXE_undofold")).unwrap();
    let holds = |text: &str| program.windows(text.len()).any(|part| part == text.as_bytes());
    assert!(holds(r#"level="asInvoker""#), "the manifest is missing");
    assert!(!holds(r#"level="requireAdministrator""#) && !holds(r#"level="highestAvailable""#));
}
