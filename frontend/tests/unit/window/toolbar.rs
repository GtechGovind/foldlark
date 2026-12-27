use backend_core::settings::Settings;

use super::*;

fn usual() -> Vec<Tool> {
    tools(&Settings::default().toolbar)
}

#[test]
fn everything_shows_where_there_is_room() {
    assert_eq!(divide(usual(), 1000.), (usual(), Vec::new()));
    assert_eq!(divide(usual(), 760.).1, []);
}

#[test]
fn a_narrow_window_keeps_what_is_done_most() {
    let (shown, rest) = divide(usual(), 500.);
    assert_eq!(shown, [Tool::Action(ActionId::Copy), Tool::Action(ActionId::Delete), Tool::New]);
    assert_eq!(shown.len() + rest.len(), usual().len());
}

#[test]
fn many_buttons_never_push_the_name_away_and_none_is_lost() {
    let all: Vec<_> = backend_core::actions::ACTIONS.iter().map(|action| Tool::Action(action.id)).collect();
    let all = [all, vec![Tool::New]].concat();
    for width in [760., 1000., 1900.] {
        let (shown, rest) = divide(all.clone(), width);
        assert!(shown.len() as f32 * BUTTON + BUTTON + NEW <= width - NAME + BUTTON, "{width}");
        assert_eq!(shown.len() + rest.len(), all.len());
        assert_eq!(shown.last(), Some(&Tool::New));
    }
    assert_eq!(divide(vec![Tool::Gap], 400.), (Vec::new(), Vec::new()));
}
