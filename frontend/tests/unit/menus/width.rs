use gpui::{Empty, TestAppContext};

use super::*;
use crate::menus::rows::Choice;

#[gpui::test]
fn a_menu_grows_with_its_words_but_not_without_end(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        crate::ui::theme::apply(&backend_core::settings::Settings::default(), cx);
    });
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let width = |name: &str, cx: &mut gpui::VisualTestContext| {
        let row = Row { name: Some(name.to_string().into()), ..Row::new("copy", "menus.copy", Choice::Nothing) };
        let mut menu = Menu::new(vec![vec![Row { sub: Some(Menu::new(vec![vec![row]])), ..row_of("Open") }]]);
        cx.update(|window, cx| fit(&mut menu, window, cx));
        menu.groups[0][0].sub.as_ref().unwrap().width
    };
    assert_eq!(width("Copy", cx), WIDTH);
    let long = width("Terminal hier als Administrator oeffnen", cx);
    assert!(long > WIDTH && long < MOST, "{long:?}");
    assert_eq!(width(&"a very long name of an app ".repeat(9), cx), MOST);
}

fn row_of(name: &'static str) -> Row {
    Row { name: Some(name.into()), ..Row::new("open", "menus.open", Choice::Nothing) }
}
