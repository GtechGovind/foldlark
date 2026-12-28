use gpui::{blue, px, red};

use super::*;

#[test]
fn an_icon_takes_the_colour_of_the_text_around_it_unless_it_has_its_own() {
    let color = |icon: Icon| icon.in_text(red()).style().text.color;
    assert_eq!(color(icon("lock", px(20.))), Some(red()));
    assert_eq!(color(icon("lock", px(20.)).text_color(blue())), Some(blue()));
}
