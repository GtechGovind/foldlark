use super::*;

#[test]
fn a_picture_arrives_as_it_was_sent() {
    let image = Image { width: 2, height: 1, rgba: vec![0, 1, 15, 16, 127, 128, 254, 255] };
    let text = serde_json::to_string(&image).unwrap();
    assert!(text.contains(r#""00010f107f80feff""#));
    assert_eq!(serde_json::from_str::<Image>(&text).unwrap(), image);
}

#[test]
fn rubbish_is_no_picture() {
    for rubbish in ["0", "0g", "ä1"] {
        let text = format!(r#"{{"width":1,"height":1,"rgba":"{rubbish}"}}"#);
        assert!(serde_json::from_str::<Image>(&text).is_err(), "{rubbish}");
    }
}

#[test]
fn a_picture_must_have_the_size_it_claims() {
    let image = |width, height, bytes| Image { width, height, rgba: vec![0; bytes] };
    assert!(image(2, 3, 24).is_whole(3));
    assert!(!image(2, 3, 24).is_whole(2));
    assert!(!image(2, 3, 23).is_whole(3));
    assert!(!image(0, 3, 0).is_whole(3));
    assert!(!image(u32::MAX, u32::MAX, 4).is_whole(u32::MAX));
}
