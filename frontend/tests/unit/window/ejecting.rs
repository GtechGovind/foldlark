use super::*;

#[test]
fn every_end_names_the_drive_and_what_is_in_the_way() {
    let who = |count: usize| (0..count).map(|at| format!("App {at}")).collect::<Vec<_>>();
    let failed = |error| said(&Ejecting::Failed(error), "Stick (E:)");
    let used = failed(EjectError::InUse(who(2)));
    assert!(used.contains("Stick (E:)") && used.contains("App 0, App 1") && !used.contains('…'));
    let many = failed(EjectError::InUse(who(9)));
    assert!(many.contains("App 3…") && !many.contains("App 4"));
    for text in [
        said(&Ejecting::WaitsForWork, "Stick (E:)"),
        said(&Ejecting::Done, "Stick (E:)"),
        failed(EjectError::InUse(Vec::new())),
        failed(EjectError::BuiltIn),
        failed(EjectError::AccessDenied),
        failed(EjectError::Gone),
        failed(EjectError::Other),
    ] {
        assert!(text.contains("Stick (E:)") && !text.contains("window."), "{text}");
    }
}
