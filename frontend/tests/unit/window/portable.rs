//! An app that runs from a folder: what its window says.

use backend_core::navigation::Place;
use gpui::TestAppContext;

use super::tests::{messages, start};
use crate::app::portable::{install, tell_read_only};

#[gpui::test]
fn a_read_only_folder_is_said_once(cx: &mut TestAppContext) {
    let (_folder, _view, cx) = start(cx, |_| Place::Home);
    cx.cx.update(tell_read_only);
    assert_eq!(messages(cx), 0);
    cx.cx.update(|cx| install(true, cx));
    for _ in 0..2 {
        cx.cx.update(tell_read_only);
        cx.run_until_parked();
        assert_eq!(messages(cx), 1);
    }
}
