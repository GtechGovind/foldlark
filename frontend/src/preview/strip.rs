//! Small pictures of the files around the shown one.

use std::{path::Path, sync::Arc};

use backend_core::items::ItemPath;
use backend_engine::media::Wanted;
use gpui::{Context, IntoElement, ObjectFit, RenderImage, Task, div, img, prelude::*, px};

use super::{Preview, PreviewEvent, to_image};
use crate::{
    app::Backend,
    home::words::name,
    ui::{
        controls::pressable,
        icons::icon,
        theme::{Colors, colors},
    },
};

/// With the space around it.
pub const HEIGHT: f32 = 96.;
/// As many as fit below a picture in a window of the usual size.
pub const COUNT: usize = 9;
const WIDTH: f32 = 84.;
/// The size in which small pictures are kept on the disk.
const EDGE: u32 = 256;

#[derive(Default)]
pub struct Strip {
    small: Vec<Small>,
    reader: Option<Task<()>>,
}

struct Small {
    path: ItemPath,
    image: Option<Arc<RenderImage>>,
}

impl Strip {
    /// Shows these files. Pictures that are here already stay, so walking through a folder does not flash.
    pub fn show(&mut self, files: Vec<Wanted>, cx: &mut Context<Preview>) {
        let mut old = std::mem::take(&mut self.small);
        self.small = files
            .iter()
            .map(|file| {
                let known = old.iter_mut().find(|small| small.path == file.path);
                Small { path: file.path.clone(), image: known.and_then(|small| small.image.take()) }
            })
            .collect();
        old.into_iter().filter_map(|small| small.image).for_each(|image| cx.drop_image(image, None));
        let missing = files.into_iter().enumerate().filter(|(at, _)| self.small[*at].image.is_none());
        let missing: Vec<_> = missing.map(|(id, file)| Wanted { id, ..file }).collect();
        // Without a picture the file has its icon, so a problem here needs no message.
        let reading = (!missing.is_empty()).then(|| Backend::engine(cx).media.thumbnails(missing, EDGE).ok()).flatten();
        self.reader = reading.map(|reading| {
            cx.spawn(async move |this, cx| {
                while let Some((at, picture)) = reading.next().await {
                    // The preview may be closed by now.
                    let _ = this.update(cx, |this, cx| {
                        if let Some(small) = this.strip.small.get_mut(at) {
                            small.image = to_image(picture);
                            cx.notify();
                        }
                    });
                }
            })
        });
    }

    pub fn is_empty(&self) -> bool {
        self.small.is_empty()
    }

    /// Gives the memory back.
    pub fn clear(&mut self, cx: &mut Context<Preview>) {
        self.show(Vec::new(), cx);
    }

    pub fn draw(&self, shown: &Path, cx: &Context<Preview>) -> impl IntoElement + use<> {
        let colors = colors(cx);
        let small = self.small.iter().enumerate().map(|(at, small)| {
            let (is_here, path) = (small.path == shown, small.path.clone());
            pressable(("preview-small", at), name(&small.path), cx)
                .debug_selector(move || format!("preview-small-{at}"))
                .aria_selected(is_here)
                .flex_none()
                // The ring lies 2 px outside the picture.
                .p(px(4.))
                .mx(px(2.))
                .border_3()
                .rounded(px(12.))
                .cursor_pointer()
                .when(is_here, |ring| ring.border_color(colors.accent))
                .child(inside(small, &colors))
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(PreviewEvent::Go(path.clone()))))
        });
        div()
            .h(px(HEIGHT))
            .flex_none()
            .px(px(20.))
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .children(small)
    }
}

fn inside(small: &Small, colors: &Colors) -> gpui::Div {
    let inside = div().relative().w(px(WIDTH)).h(px(54.)).rounded(px(7.)).bg(colors.background);
    match &small.image {
        Some(image) => inside
            .child(img(image.clone()).absolute().inset_0().size_full().rounded(px(7.)).object_fit(ObjectFit::Cover)),
        None => inside.flex().items_center().justify_center().child(icon("image", px(20.)).text_color(colors.muted)),
    }
}

#[cfg(test)]
impl Strip {
    pub fn pictures(&self) -> Vec<Option<Arc<RenderImage>>> {
        self.small.iter().map(|small| small.image.clone()).collect()
    }
}
