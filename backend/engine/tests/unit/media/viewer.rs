use super::*;

#[test]
fn answers_that_make_no_sense_are_refused() {
    let pages = |pages: Vec<(f32, f32)>| facts(Kind::Pdf, Answer::Pages(pages)).map(|_| ());
    assert_eq!(pages(vec![(600., 800.)]), Ok(()));
    for wrong in
        [vec![], vec![(0., 5.)], vec![(f32::NAN, 5.)], vec![(1., f32::INFINITY)], vec![(1., 1.); MAX_PAGES + 1]]
    {
        assert_eq!(pages(wrong), Err("damaged"));
    }
    assert!(facts(Kind::Icon, Answer::Sizes(vec![(16, 5000)])).is_err());
    assert!(facts(Kind::Icon, Answer::Pages(vec![(1., 1.)])).is_err());
    for seconds in [f64::NAN, -1., 1e300] {
        assert!(facts(Kind::Media, Answer::Media { seconds, picture: None, has_sound: true }).is_err());
    }
    let huge = Answer::Media { seconds: 1., picture: Some((u32::MAX, 2)), has_sound: true };
    assert!(facts(Kind::Media, huge).is_err());
}

#[test]
fn a_picture_is_never_larger_than_its_memory() {
    let canvas = SharedMemory::new(16).unwrap();
    assert!(picture(&canvas, 2, 2).is_ok());
    for (width, height) in [(3, 2), (0, 2), (u32::MAX, u32::MAX), (1 << 31, 1 << 31)] {
        assert_eq!(picture(&canvas, width, height), Err("damaged"));
    }
}

#[test]
fn only_known_reasons_come_out() {
    assert_eq!(code(&PluginError::Failed("needs_password".into())), "needs_password");
    assert_eq!(code(&PluginError::Failed("C:/secret".into())), "damaged");
    assert_eq!(code(&PluginError::Missing), "viewer_missing");
}
