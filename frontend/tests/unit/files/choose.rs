use gpui::TestAppContext;

use super::*;
use crate::files::tests::{Test, many};

#[gpui::test]
fn the_filter_finds_the_columns_of_windows_too(cx: &mut TestAppContext) {
    let test = Test::with(many(2), cx);
    let folder = test.view.clone();
    let chooser = test.cx.update(|window, cx| cx.new(|cx| Chooser::new(folder, window, cx)));
    let ends = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while chooser.read_with(test.cx, |chooser, _| chooser.found.len()) < 100 {
        assert!(std::time::Instant::now() < ends, "Windows did not name its columns");
        test.cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let first = chooser.read_with(test.cx, |chooser, _| chooser.found[0].0.clone());
    assert_eq!(first, ColumnId::Type);
    test.cx.update(|window, cx| {
        let filter = chooser.read(cx).filter.clone();
        filter.update(cx, |filter, cx| filter.set_value("CHECKSUM", window, cx));
        chooser.update(cx, Chooser::find);
    });
    let found = chooser.read_with(test.cx, |chooser, _| chooser.found.clone());
    assert!(found.iter().any(|(id, _)| *id == ColumnId::Checksum) && found.len() < 20, "{found:?}");
}
