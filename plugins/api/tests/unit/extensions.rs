use serde_json::{from_value, json, to_value};

use super::*;

#[test]
fn base64_of_every_length_comes_back() {
    for (text, bytes) in [("", ""), ("Zg==", "f"), ("Zg", "f"), ("Zm8=", "fo"), ("Zm9v", "foo"), ("Zm9vYg==", "foob")] {
        assert_eq!(from_base64(text).unwrap(), bytes.as_bytes(), "{text}");
    }
    assert_eq!(from_base64("+/+/"), Some(vec![0xfb, 0xff, 0xbf]));
    for bad in ["Z", "Zm9v\n", "Zm9v!", "ä", "Zm9vY"] {
        assert_eq!(from_base64(bad), None, "{bad}");
    }
}

/// Add-ons of others send and read exactly this. When this test fails, their authors have to change something.
#[test]
fn the_messages_stay_as_they_are() {
    let item = Item { name: Some("a.txt".into()), size: Some(3), changed: Some(0), is_folder: false, file: Some(8) };
    let sent = json!({"name": "a.txt", "size": 3, "changed": 0, "is_folder": false, "file": 8});
    let action = Question::Action { id: "count".into(), items: vec![item.clone()] };
    assert_eq!(to_value(action).unwrap(), json!({"Action": {"id": "count", "items": [sent]}}));
    let column = Question::Column { id: "lines".into(), items: vec![item.clone()] };
    assert_eq!(to_value(column).unwrap(), json!({"Column": {"id": "lines", "items": [sent]}}));
    let view = Question::View { id: "log".into(), item, width: 8, height: 9 };
    assert_eq!(to_value(view).unwrap(), json!({"View": {"id": "log", "item": sent, "width": 8, "height": 9}}));

    assert_eq!(from_value::<Made>(json!({})).unwrap(), Made::default());
    let made: Made = from_value(json!({
        "tell": "Done",
        "files": [{"name": "a", "content": {"Text": "x"}}, {"name": "b", "content": {"Base64": "AAE="}}],
    }))
    .unwrap();
    assert_eq!(made.tell.as_deref(), Some("Done"));
    let bytes: Vec<_> = made.files.into_iter().map(|file| file.content.bytes().unwrap()).collect();
    assert_eq!(bytes, [b"x".to_vec(), vec![0, 1]]);
    assert!(from_value::<Made>(json!({"delete": ["a"]})).is_err());

    assert_eq!(from_value::<Shown>(json!({"Text": "x"})).unwrap(), Shown::Text("x".into()));
    assert_eq!(from_value::<Shown>(json!({"Table": [["x"]]})).unwrap(), Shown::Table(vec![vec!["x".into()]]));
    let picture = Shown::Picture { width: 1, height: 1, base64: "AAAAAA==".into() };
    assert_eq!(
        from_value::<Shown>(json!({"Picture": {"width": 1, "height": 1, "base64": "AAAAAA=="}})).unwrap(),
        picture
    );
}
