use super::*;

#[test]
fn a_line_is_valid_json_with_only_the_fields_that_are_set() {
    let mut text = String::new();
    let line = Line {
        time: SystemTime::UNIX_EPOCH,
        event: "folder.open",
        ending: ".done",
        job: Some(7),
        ms: Some(27),
        ..Line::new()
    };
    line.write(&mut text);
    assert_eq!(
        text,
        "{\"time\":\"1970-01-01T00:00:00.000Z\",\"level\":\"info\",\"event\":\"folder.open.done\",\"job\":7,\"ms\":27}\n"
    );
}
