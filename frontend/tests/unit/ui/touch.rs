use gpui::{ScrollDelta, point};

use super::*;

fn scroll(delta: ScrollDelta, source: ScrollSource) -> ScrollEvent {
    ScrollEvent { delta, source, ..ScrollEvent::default() }
}

#[test]
fn targets_are_large_only_for_fingers() {
    assert_eq!((target(30.), target(50.)), (30., 50.));
    set(true);
    select_several(true);
    assert_eq!((target(30.), target(50.)), (44., 50.));
    set(false);
    assert!(target(30.) == 30. && !selects_several());
}

#[test]
fn two_fingers_zoom_as_far_as_they_go_apart_and_the_wheel_as_before() {
    for times in [0.5, 1., 1.3, 4.] {
        let delta = ScrollDelta::Pixels(point(px(0.), px(zoom_to_scroll(times))));
        assert!((zoom_of(&scroll(delta, ScrollSource::Touch), 1.25) - times).abs() < 0.001);
    }
    let notch = ScrollDelta::Lines(point(0., 3.));
    assert!((zoom_of(&scroll(notch, ScrollSource::Pointer), 1.25) - 1.25).abs() < 0.001);
}
