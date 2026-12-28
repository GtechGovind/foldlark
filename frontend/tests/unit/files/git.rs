//! What Git says about the items: marks, words and the branch.

use std::{collections::HashMap, sync::Arc};

use backend_core::settings::ViewAs;
use backend_engine::git::{Found, GitEvent, State};
use gpui::TestAppContext;

use super::tests::{Test, named};

fn found(states: &[(&str, State)]) -> Found {
    let states: HashMap<_, _> = states.iter().map(|(name, state)| ((*name).to_owned(), *state)).collect();
    Found { branch: Some("main".into()), states: Arc::new(states), is_complete: true, ..Found::default() }
}

impl Test<'_> {
    fn git(&mut self, found: Found) {
        self.view.update(self.cx, |view, cx| view.git_news(GitEvent::Found(found), cx));
        self.cx.run_until_parked();
    }
}

#[gpui::test]
fn each_state_has_a_shape_and_words(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.txt", "b.txt", "c.txt", "d.txt", "e.txt", "f.txt"]), cx);
    let states = [State::Changed, State::New, State::Staged, State::Conflict, State::Ignored];
    let names = ["a.txt", "b.txt", "c.txt", "d.txt", "e.txt"];
    test.git(found(&names.into_iter().zip(states).collect::<Vec<_>>()));
    for view_as in [ViewAs::Rows, ViewAs::Names, ViewAs::Icons, ViewAs::Tiles] {
        test.view.update(test.cx, |view, cx| view.show_as(view_as, cx));
        test.cx.run_until_parked();
        for shape in ["git-edit", "git-plus", "git-check", "git-warning"] {
            assert!(test.cx.debug_bounds(shape).is_some(), "{shape}, {view_as:?}");
        }
    }
    let words: Vec<_> = test.view.read_with(test.cx, |view, _| {
        (0..6).map(|item| view.with_git_words(item, &view.rows.items[item].name.clone().into())).collect()
    });
    assert_eq!(words[0], "a.txt, Changed since the last commit");
    assert_eq!(words[5], "f.txt", "nothing about an item without a change");
    let unique: std::collections::HashSet<_> = words.iter().map(|words| words.split_once(", ")).collect();
    assert_eq!(unique.len(), 6);
}

#[gpui::test]
fn the_branch_is_named_and_a_new_look_does_not_flicker(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.txt"]), cx);
    assert_eq!(test.view.read_with(test.cx, |view, _| view.branch()), None);
    test.git(Found { gone: 2, ..found(&[("a.txt", State::Changed)]) });
    let branch = test.view.read_with(test.cx, |view, _| view.branch()).unwrap();
    assert_eq!((branch.name.as_ref(), branch.words.as_ref()), ("main", "Git branch main"));
    assert_eq!(branch.gone.as_deref(), Some("2 deleted"));

    test.git(Found { is_complete: false, ..found(&[]) });
    assert_eq!(test.view.read_with(test.cx, |view, _| view.git_state(0)), Some(State::Changed));
    test.git(Found { branch: None, commit: Some("1a2b3c4".into()), ..found(&[]) });
    assert_eq!(test.view.read_with(test.cx, |view, _| view.git_state(0)), None);
    let branch = test.view.read_with(test.cx, |view, _| view.branch()).unwrap();
    assert_eq!(branch.words, "Git commit 1a2b3c4");

    test.view.update(test.cx, |view, cx| view.git_news(GitEvent::Unreadable, cx));
    let branch = test.view.read_with(test.cx, |view, _| view.branch()).unwrap();
    assert_eq!(branch.words, "The Git repository here cannot be read");
    test.view.update(test.cx, |view, cx| view.git_news(GitEvent::None, cx));
    assert_eq!(test.view.read_with(test.cx, |view, _| view.branch()), None);
}

#[gpui::test]
fn the_switch_takes_everything_away(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.txt"]), cx);
    test.git(found(&[("a.txt", State::New)]));
    test.view.update(test.cx, |view, cx| {
        view.seen.show_git = false;
        view.go_on_with_git(cx);
        assert_eq!((view.branch(), view.git_state(0)), (None, None));
    });
}
