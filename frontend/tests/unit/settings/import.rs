use super::*;

#[test]
fn the_summary_names_only_what_there_is() {
    assert_eq!(summary(&Imported::default()), "Nothing new");
    assert_eq!(summary(&Imported { pins: 1, gone: 0, settings: 4 }), "1 pin, 4 settings");
    assert_eq!(summary(&Imported { pins: 0, gone: 2, settings: 1 }), "1 setting, 2 pins to missing folders left out");
}
