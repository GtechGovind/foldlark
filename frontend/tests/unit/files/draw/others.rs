use std::{path::Path, sync::mpsc::channel};

use backend_engine::media::Picture;
use gpui::TestAppContext;

use super::*;
use crate::files::draw::pictures::key_in;
use crate::files::tests::{Test, item, named};

fn picture() -> Picture {
    Picture { width: 1, height: 1, pixels: vec![1, 2, 3, 255] }
}

fn key(name: &str) -> u64 {
    key_in(Path::new(""), name)
}

#[test]
fn shortcuts_are_known_without_asking() {
    assert!(is_link(&item("a.LNK")) && is_link(&item("b.url")));
    assert!(!is_link(&item("a.txt")) && !is_link(&item("lnk")));
}

#[test]
fn what_scrolls_away_is_forgotten_and_what_had_no_answer_is_asked_again() {
    let mut others = Others::default();
    let mut add = |name: &str, looks: Vec<Look>, is_complete| {
        let mut known = Known { is_complete, ..Known::default() };
        looks.into_iter().for_each(|look| known.add(look));
        others.known.insert(key(name), known);
    };
    add("far", vec![Look::Icon(picture()), Look::Badges(vec![Badge::Link, Badge::Other(picture())])], true);
    add("near", vec![Look::Icon(picture()), Look::Inside(picture())], false);
    add("none", vec![], true);
    add("waits", vec![], false);
    let old = others.keep_only(&["near", "none", "waits"].map(key).into());
    assert_eq!(old.len(), 2, "the badge that is ours has no image");
    let left: HashSet<u64> = others.known.keys().copied().collect();
    assert_eq!(left, ["near", "none"].map(key).into());
    assert!(matches!(others.found(key("near")), Some(Found::Inside(_))), "what is inside says more than the icon");
    assert!(others.found(key("none")).is_none());
}

#[gpui::test]
fn answers_go_to_the_files_they_are_about(cx: &mut TestAppContext) {
    let mut test = Test::with(named(&["a.doc", "b.xyz"]), cx);
    test.cx.executor().advance_clock(std::time::Duration::from_millis(100));
    test.until("the plugin that is not there was asked", |view| {
        view.pictures.others.known.values().all(|known| known.is_complete) && view.pictures.others.known.len() == 2
    });
    let (answer, answers) = channel::<(usize, Look)>();
    let running = Running::start("test", move |events, _| {
        while let Ok(look) = answers.recv() {
            events.send(look);
        }
    });
    test.view.update(test.cx, |view, cx| {
        let keys = ["a.doc", "b.xyz"].map(key).to_vec();
        view.pictures.others.reader = Some(FolderView::read_others(running.unwrap(), keys, cx));
    });
    answer.send((1, Look::Icon(picture()))).unwrap();
    answer.send((0, Look::Badges(vec![Badge::Shared]))).unwrap();
    answer.send((7, Look::Icon(picture()))).unwrap();
    drop(answer);
    test.until("both arrive", |view| {
        let known = &view.pictures.others.known;
        known[&key("b.xyz")].icon.is_some() && matches!(known[&key("a.doc")].signs[..], [Sign::Ours("share")])
    });
    test.cx.run_until_parked();
}
