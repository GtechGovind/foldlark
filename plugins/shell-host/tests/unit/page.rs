use super::*;

#[test]
fn a_window_of_one_colour_is_empty() {
    let mut image = Image { width: 2, height: 1, rgba: vec![255; 8] };
    assert!(is_empty(&image));
    image.rgba[4] = 0;
    assert!(!is_empty(&image));
}

#[test]
fn a_hidden_window_has_the_size_asked_for() {
    let window = Hidden::new(30, 20).unwrap();
    answer_messages();
    let image = window.picture().unwrap();
    assert_eq!((image.width, image.height), (30, 20));
    assert!(image.is_whole(30) && image.rgba.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255));
}
