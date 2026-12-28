use super::*;

fn at(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

fn touch(input: Option<PlatformInput>) -> (u64, TouchPhase) {
    let Some(PlatformInput::Touch(event)) = input else { panic!("no touch") };
    (event.id.0, event.phase)
}

/// Whether it zooms, how far it goes, and the phase.
fn scroll(input: Option<PlatformInput>) -> (bool, f32, f32, TouchPhase) {
    let Some(PlatformInput::Scroll(event)) = input else { panic!("no scroll") };
    let delta = event.delta.pixel_delta(px(1.));
    assert!(event.modifiers.control != event.modifiers.alt);
    (event.modifiers.control, delta.x.into(), delta.y.into(), event.touch_phase)
}

#[test]
fn one_finger_is_told_as_it_is_with_a_new_number_each_time() {
    let mut fingers = Fingers::default();
    assert_eq!(touch(fingers.hear(7, Does::Touch, at(1., 1.))), (1, TouchPhase::Started));
    assert_eq!(touch(fingers.hear(7, Does::Move, at(2., 1.))), (1, TouchPhase::Moved));
    assert_eq!(touch(fingers.hear(7, Does::Lift, at(2., 1.))), (1, TouchPhase::Ended));
    assert!(fingers.is_empty());
    assert_eq!(touch(fingers.hear(7, Does::Touch, at(1., 1.))), (2, TouchPhase::Started));
    assert_eq!(touch(fingers.hear(7, Does::Lose, at(1., 1.))), (2, TouchPhase::Cancelled));
    // Windows says twice that a finger is gone, and tells of some that never touched here.
    for does in [Does::Lose, Does::Lift, Does::Move] {
        assert!(fingers.hear(7, does, at(1., 1.)).is_none());
    }
}

#[test]
fn two_fingers_zoom_or_move_but_never_both() {
    let mut fingers = Fingers::default();
    fingers.hear(1, Does::Touch, at(100., 100.));
    assert_eq!(touch(fingers.hear(2, Does::Touch, at(200., 100.))), (1, TouchPhase::Cancelled));
    assert!(fingers.hear(2, Does::Move, at(204., 100.)).is_none());
    let (is_zoom, _, far, phase) = scroll(fingers.hear(2, Does::Move, at(300., 100.)));
    assert_eq!((is_zoom, far.round(), phase), (true, 100., TouchPhase::Started));
    // Both go down now, but this is still about how far apart they are.
    let (is_zoom, _, _, phase) = scroll(fingers.hear(1, Does::Move, at(100., 300.)));
    assert_eq!((is_zoom, phase), (true, TouchPhase::Moved));
    assert_eq!(scroll(fingers.hear(1, Does::Lift, at(100., 300.))).3, TouchPhase::Ended);
    // The other one alone does nothing any more, also when a third comes.
    assert!(fingers.hear(2, Does::Move, at(0., 0.)).is_none());
    assert!(fingers.hear(3, Does::Touch, at(5., 5.)).is_none());
    assert!(fingers.hear(3, Does::Lift, at(5., 5.)).is_none());
    assert!(fingers.hear(2, Does::Lift, at(0., 0.)).is_none() && fingers.is_empty());

    fingers.hear(1, Does::Touch, at(100., 100.));
    fingers.hear(2, Does::Touch, at(200., 100.));
    assert!(fingers.hear(1, Does::Move, at(100., 108.)).is_none());
    let mut told = vec![fingers.hear(2, Does::Move, at(200., 116.)), fingers.hear(1, Does::Move, at(100., 140.))];
    let far: f32 = told.drain(..).map(|input| scroll(input).2).sum();
    assert_eq!(far, 28.);
}
