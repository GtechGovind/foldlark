use super::*;

/// Only asks. Nothing is written, and no window opens.
#[test]
fn asking_for_a_burner_ends_with_an_answer() {
    let can = can_burn();
    println!("a disc can be burned: {can}");
    // The burner of Windows answers on every PC, also without a disc drive.
    let has = on_com_thread(|| unsafe { burner()?.HasRecordableDrive() }).unwrap().unwrap();
    println!("there is a burner: {}", has.as_bool());
    assert!(has.as_bool() || !can);
}

#[test]
fn what_is_no_disc_drive_has_no_disc() {
    assert!(!has_disc(Path::new("not a drive")));
}
