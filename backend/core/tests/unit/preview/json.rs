use super::*;

fn shown(text: &str) -> Vec<String> {
    let line = |line: &JsonLine| {
        let name = line.name.as_ref().map(|name| format!("{name}: ")).unwrap_or_default();
        format!("{}{name}{:?} {}", "  ".repeat(line.depth), line.value, line.inside)
    };
    read_json(text).unwrap().iter().map(line).collect()
}

#[test]
fn lines_keep_their_order_and_know_what_is_inside() {
    let text = "\u{FEFF} {\"z\": [1, 2.50, {}], \"a\": {\"b\": null}, \"c\": \"x\"} ";
    let expected = [
        "Object(3) 7",
        "  z: List(3) 3",
        "    Number(\"1\") 0",
        "    Number(\"2.50\") 0",
        "    Object(0) 0",
        "  a: Object(1) 1",
        "    b: Word(\"null\") 0",
        "  c: Text(\"x\") 0",
    ];
    assert_eq!(shown(text), expected);
}

#[test]
fn signs_in_texts_are_read() {
    let text = |json: &str| match &read_json(json).unwrap()[0].value {
        JsonValue::Text(text) => text.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(text(r#""a\n\"\\\/\u00e9\ud83d\ude00é""#), "a\n\"\\/é😀é");
    assert_eq!(text(r#""\ud83dx""#), "\u{FFFD}x");
}

#[test]
fn wrong_or_endless_json_is_refused() {
    for wrong in [
        "",
        "{",
        "[1,]",
        "{\"a\"}",
        "[1] 2",
        "nul",
        "\"a",
        "\"\\x\"",
        "\"\\u12",
        "\"\\u12é4\"",
        "// a\n1",
        "-",
        "[1 2]",
    ] {
        assert_eq!(read_json(wrong), None, "{wrong}");
    }
    assert_eq!(read_json(&"[".repeat(1_000_000)), None);
    assert_eq!(read_json(&format!("[{}1]", "1,".repeat(MAX_LINES))), None);
}

#[test]
fn lines_become_json_again() {
    let text = r#"{"a": [1, {"b": "x\"\n"}, []], "c": null, "d": {}}"#;
    let lines = read_json(text).unwrap();
    let written = write_json(&lines);
    assert_eq!(read_json(&written).unwrap(), lines);
    assert!(
        written.starts_with("{\n  \"a\": [\n    1,\n    {\n      \"b\": \"x\\\"\\n\"\n    },\n    []\n  ],\n"),
        "{written}"
    );
    // One value of it.
    let list = lines.iter().position(|line| line.name.as_deref() == Some("a")).unwrap();
    assert_eq!(write_json(&lines[list..]), "[\n  1,\n  {\n    \"b\": \"x\\\"\\n\"\n  },\n  []\n]");
    assert_eq!(write_json(&lines[lines.len() - 1..]), "{}");
    assert_eq!(write_json(&[]), "");
}
