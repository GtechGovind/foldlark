//! Nothing here holds real keys: they belong to the person at this PC.

use backend_engine::Engine;
use gpui::TestAppContext;

use super::*;

#[gpui::test]
fn only_the_copy_that_others_reach_holds_the_keys(cx: &mut TestAppContext) {
    let folder = std::env::temp_dir().join(format!("summon-test-{}", std::process::id()));
    cx.update(|cx| {
        Backend::install(Engine::new(&folder), cx);
        Backend::engine(cx).settings.try_out(|settings| settings.summon = SummonKeys::CtrlShiftF12);
        follow(cx);
        assert_eq!(cx.default_global::<Summon>().keys, SummonKeys::Off);
        assert!(cx.default_global::<Summon>().job.is_none());
    });
}

#[gpui::test]
fn keys_of_another_app_are_told_once_there_is_a_window(cx: &mut TestAppContext) {
    let folder = std::env::temp_dir().join(format!("summon-taken-test-{}", std::process::id()));
    cx.update(|cx| {
        Backend::install(Engine::new(&folder), cx);
        cx.default_global::<Summon>().keys = SummonKeys::CtrlShiftF12;
        assert!(!is_taken(cx));
        set_taken(cx);
        say_if_taken(cx);
        assert!(is_taken(cx));
        assert_eq!(cx.default_global::<Summon>().taken, Taken::Untold);
    });
    cx.add_empty_window();
    cx.update(|cx| {
        say_if_taken(cx);
        assert_eq!(cx.default_global::<Summon>().taken, Taken::Told);
        // Another choice starts anew. Here it is "Off".
        follow(cx);
        assert!(!is_taken(cx));
    });
}
