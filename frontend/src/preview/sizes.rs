//! All sizes of an icon, each as large as it is.

use std::sync::Arc;

use backend_engine::media::Picture;
use gpui::{Context, RenderImage, Role, ScrollHandle, Subscription, Window, div, img, prelude::*, px};
use gpui_component::scroll::Scrollbar;

use super::pixels::to_image;
use crate::ui::{
    text::t,
    theme::{colors, letters},
};

const GAP: f32 = 28.;
/// What a key scrolls.
const STEP: f32 = 60.;

pub struct SizesView {
    /// The width and height that the file says.
    pictures: Vec<((u32, u32), Arc<RenderImage>)>,
    scroll: ScrollHandle,
    _released: Subscription,
}

impl SizesView {
    pub fn new(pictures: Vec<Picture>, cx: &mut Context<Self>) -> Self {
        // GPUI keeps drawn pictures in graphics memory until it is told.
        let released = cx.on_release(|this, cx| {
            for (_, image) in this.pictures.drain(..) {
                cx.drop_image(image, None);
            }
        });
        let image = |picture: Picture| Some(((picture.width, picture.height), to_image(picture)?));
        let pictures = pictures.into_iter().filter_map(image).collect();
        Self { pictures, scroll: ScrollHandle::new(), _released: released }
    }

    pub fn count(&self) -> usize {
        self.pictures.len()
    }

    /// Returns whether the key did something here.
    pub fn key(&self, key: &str, cx: &mut Context<Self>) -> bool {
        let step = match key {
            "up" => STEP,
            "down" => -STEP,
            _ => return false,
        };
        let mut offset = self.scroll.offset();
        offset.y = (offset.y + px(step)).clamp(-self.scroll.max_offset().y, px(0.));
        self.scroll.set_offset(offset);
        cx.notify();
        true
    }
}

impl Render for SizesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (colors, scale) = (colors(cx), window.scale_factor());
        let pictures = self.pictures.iter().enumerate().map(|(at, ((width, height), image))| {
            let name = format!("{width} x {height}");
            div()
                .id(("preview-size", at))
                .role(Role::Image)
                .aria_label(name.clone())
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                // One pixel of the file is one pixel of the screen, so that nothing is blurred.
                .child(img(image.clone()).w(px(*width as f32 / scale)).h(px(*height as f32 / scale)))
                .child(div().text_size(letters(13., cx)).text_color(colors.muted).child(name))
        });
        let all = div()
            .id("preview-sizes")
            .debug_selector(|| "preview-sizes".into())
            .role(Role::Group)
            .aria_label(t("preview.sizes"))
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        let wrapped = div()
            .min_h_full()
            .flex()
            .flex_wrap()
            .items_end()
            .content_center()
            .justify_center()
            .gap(px(GAP))
            .p(px(GAP))
            .children(pictures);
        div()
            .relative()
            .size_full()
            .child(all.child(wrapped))
            .child(div().absolute().inset_0().child(Scrollbar::vertical(&self.scroll)))
    }
}
