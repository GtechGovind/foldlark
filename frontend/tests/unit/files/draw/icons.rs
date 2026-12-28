use gpui::{InteractiveElement, TestAppContext, VisualTestContext, point, size};

use super::*;

#[gpui::test]
fn a_tall_and_a_wide_picture_stay_in_their_place(cx: &mut TestAppContext) {
    let cx: &mut VisualTestContext = cx.add_empty_window();
    for (width, height) in [(400, 1000), (1000, 400)] {
        let frame = image::Frame::new(image::RgbaImage::new(width, height));
        let picture = Arc::new(RenderImage::new(vec![frame]));
        let room = size(px(400.), px(400.));
        cx.draw(point(px(0.), px(0.)), room, |_, _| {
            // As in the view with icons.
            let picture = div().relative().child(cut(picture, 128., 88.).debug_selector(|| "picture".into()));
            div().h(px(92.)).flex_none().flex().items_center().child(picture)
        });
        assert_eq!(cx.debug_bounds("picture").unwrap().size, size(px(128.), px(88.)));
    }
}
