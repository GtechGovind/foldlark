use super::*;

/// Only reads. A PC in a test farm may have no disk that Windows describes.
#[test]
fn every_drive_gets_an_answer_or_none() {
    let windows = std::env::var("SystemDrive").unwrap() + "\\";
    let answers = health(&[Path::new(&windows), Path::new("not a drive")]);
    println!("{answers:?}");
    assert_eq!(answers.len(), 2);
    assert_eq!(answers[1], None);
}
