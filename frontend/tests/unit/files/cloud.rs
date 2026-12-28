use super::*;
use crate::files::tests::{Test, named};
use gpui::TestAppContext;

#[gpui::test]
fn each_state_has_a_sign_and_words(cx: &mut TestAppContext) {
    use CloudState::{AlwaysKept, Failed, OnThisPc, OnlineOnly, Syncing};
    let mut rows = named(&["a.txt", "b.txt"]);
    std::sync::Arc::make_mut(&mut rows.items)[1].cloud_only = true;
    let test = Test::with(rows, cx);
    let label = |view: &FolderView, item| view.label(item, &"name".into()).to_string();
    test.view.update(test.cx, |view, _| {
        assert_eq!((view.cloud_of(0), view.cloud_of(1)), (None, Some(OnlineOnly)));
        assert_eq!(label(view, 0), "name");
        assert!(!view.is_in_cloud());
        let (mut signs, mut texts) = (Vec::new(), Vec::new());
        for state in [OnlineOnly, OnThisPc, AlwaysKept, Syncing, Failed] {
            view.clouds.states.insert("a.txt".into(), state);
            assert_eq!(view.cloud_of(0), Some(state));
            assert!(!signs.contains(&sign(state)) && !texts.contains(&label(view, 0)));
            signs.push(sign(state));
            texts.push(label(view, 0));
        }
        assert!(view.is_in_cloud());
        assert!(texts.iter().all(|text| text.starts_with("name, ") && !text.contains("files.")));
    });
}
