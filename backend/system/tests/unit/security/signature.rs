use std::{env, fs};

use super::*;
use crate::folders::test_folder::TestFolder;

fn windows(name: &str) -> std::path::PathBuf {
    Path::new(&env::var_os("SystemRoot").unwrap()).join(name)
}

#[test]
fn programs_of_windows_are_signed_inside_or_in_a_list() {
    for name in ["explorer.exe", r"System32\notepad.exe"] {
        let Some(Signature::Valid { signer }) = signature(&windows(name)) else { panic!("{name} is not signed") };
        assert!(signer.contains("Microsoft"), "{signer}");
    }
}

#[test]
fn a_changed_program_is_noticed() {
    let folder = TestFolder::new();
    let mut program = fs::read(windows("explorer.exe")).unwrap();
    // Far behind the start, so that it is still a program.
    let middle = program.len() / 2;
    program[middle] ^= 0xFF;
    let copy = folder.0.join("copy.exe");
    fs::write(&copy, program).unwrap();
    assert!(matches!(signature(&copy), Some(Signature::NotValid { .. })));
}

#[test]
fn other_files_have_no_signature() {
    let folder = TestFolder::new();
    assert_eq!(signature(&folder.file("a.txt")), Some(Signature::None));
    assert_eq!(signature(&folder.file("not a program.exe")), Some(Signature::None));
    assert_eq!(signature(&folder.0.join("gone.exe")), None);
}
