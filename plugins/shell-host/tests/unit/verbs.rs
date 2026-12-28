use super::*;
use crate::test_files::Temp;

#[test]
fn commands_of_the_app_are_left_out() {
    // Only reads what is on this PC. "open" and "find" are on every Windows.
    for kind in ["Directory", "Folder", "Drive", r"Directory\Background", "*"] {
        for (name, verb) in of_kind(kind, 1) {
            assert!(!OURS.contains(&name.as_str()));
            assert!(!verb.label.is_empty() && !verb.label.contains(['&', '@']), "{}", verb.label);
            assert_eq!(verb.choice, Choice::Verb { key: kind.into(), verb: verb_name(&verb) });
        }
    }
}

fn verb_name(verb: &Verb) -> String {
    let Choice::Verb { verb, .. } = &verb.choice else { panic!() };
    verb.clone()
}

#[test]
fn what_is_gone_is_not_run() {
    let folder = Temp::new();
    let target = Target { folder: folder.0.clone(), items: Vec::new(), is_drop: false };
    assert_eq!(run("no-such-kind-7f3a", "open", &target), Err("changed"));
    let gone = Target { folder: folder.0.join("gone"), items: Vec::new(), is_drop: false };
    assert_eq!(run("Directory", "open", &gone), Err("not_found"));
}
