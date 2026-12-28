use backend_core::preview::read_json;
use gpui::{AppContext, TestAppContext};

use super::*;

fn names(view: &TreeView) -> Vec<&str> {
    view.visible.iter().map(|at| view.lines[*at].name.as_deref().unwrap_or("-")).collect()
}

#[gpui::test]
fn lines_fold_and_unfold(cx: &mut TestAppContext) {
    let lines = read_json(r#"{"a": {"b": 1, "c": [2, 3]}, "d": "text"}"#).unwrap();
    let view = cx.new(|_| TreeView::new(lines));
    view.update(cx, |view, cx| {
        assert_eq!(names(view), ["-", "a", "b", "c", "-", "-", "d"]);
        assert!(view.key("down", cx) && view.key("enter", cx));
        assert_eq!(names(view), ["-", "a", "d"]);
        assert_eq!(view.current().unwrap(), "{\n  \"b\": 1,\n  \"c\": [\n    2,\n    3\n  ]\n}");
        // With Shift it folds only what is open, and opens only what is folded.
        view.key("left", cx);
        assert_eq!(names(view), ["-", "a", "d"]);
        view.key("right", cx);
        assert_eq!(names(view).len(), 7);
        view.key("end", cx);
        assert_eq!(view.current().unwrap(), "text");
        view.key("home", cx);
        view.key("up", cx);
        assert_eq!(view.now, 0);
        assert!(!view.key("x", cx));
    });
}

#[gpui::test]
fn a_large_file_opens_folded(cx: &mut TestAppContext) {
    let one = r#"{"name": {"first": 1}}"#;
    let text = format!("[{}]", vec![one; 400].join(","));
    let view = cx.new(|_| TreeView::new(read_json(&text).unwrap()));
    // The list, each of its objects and their names, but not what is in those.
    view.read_with(cx, |view, _| assert_eq!((view.values(), view.visible.len()), (1201, 801)));
}
