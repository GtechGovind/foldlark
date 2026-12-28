use super::*;

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| name.to_string()).collect()
}

#[test]
fn the_usual_toolbar_can_be_read_back() {
    let usual = toolbar();
    assert_eq!(tools(&usual).iter().map(|tool| tool.name()).collect::<Vec<_>>(), usual);
    assert_eq!(usual.first().map(String::as_str), Some("cut"));
}

#[test]
fn unknown_and_double_tools_are_left_out() {
    let read = tools(&names(&["copy", "from_the_future", "gap", "copy", "gap", "new", "arrange"]));
    assert_eq!(read, [Tool::Action(ActionId::Copy), Tool::Gap, Tool::Gap, Tool::New, Tool::Arrange]);
    assert_eq!(tools(&vec!["gap".into(); 100_000]).len(), MOST_TOOLS);
    assert!(tools(&[]).is_empty());
}

#[test]
fn every_part_of_home_is_there_once() {
    use HomePart::*;
    assert_eq!(home_parts(&home_order()), HomePart::ALL);
    assert_eq!(
        home_parts(&names(&["recent", "weather", "continue"])),
        [Recent, Continue, Devices, Apps, Together, Downloads, Drives]
    );
    assert_eq!(home_parts(&names(&["apps", "apps"])), [Apps, Continue, Devices, Together, Downloads, Recent, Drives]);
    assert_eq!(home_parts(&[]), HomePart::ALL);
}
