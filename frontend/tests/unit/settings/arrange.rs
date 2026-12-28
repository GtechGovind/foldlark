use super::*;

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| name.to_string()).collect()
}

#[test]
fn a_part_of_home_moves_and_unknown_ones_are_kept() {
    let start = names(&["continue", "devices", "apps", "together", "downloads", "recent", "drives"]);
    let swapped = names(&["devices", "continue", "apps", "together", "downloads", "recent", "drives"]);
    assert_eq!(moved(&start, 0, 1), swapped);
    assert_eq!(
        moved(&names(&["weather", "recent"]), 0, 1),
        names(&["continue", "recent", "devices", "apps", "together", "downloads", "drives", "weather"])
    );
    assert_eq!(moved(&start, 6, 7), start);
}

#[test]
fn every_tool_has_a_name_and_an_icon() {
    let actions = ACTIONS.iter().map(|action| Tool::Action(action.id));
    for tool in actions.chain([Tool::Gap, Tool::Arrange, Tool::New]) {
        let (name, sign) = about(tool);
        assert_ne!(t(name), name);
        assert!(!sign.is_empty());
    }
}
