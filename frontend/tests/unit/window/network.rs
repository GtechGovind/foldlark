use super::*;

#[test]
fn every_end_names_the_drive() {
    use Disconnecting::{Done, Failed, InUse, WaitsForWork};
    for news in [WaitsForWork, Done, InUse, Failed("other")] {
        let text = said(news, "Files (Z:)");
        assert!(text.contains("Files (Z:)") && !text.contains("window."), "{text}");
    }
}
