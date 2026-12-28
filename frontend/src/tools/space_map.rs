//! Draws the map: each part of a folder is a box, as large as the room it takes. The largest files are beside it.

use backend_engine::space::{Part, Space};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, div, px, relative,
};
use gpui_component::scroll::ScrollableElement;

use super::space::SpaceView;
use crate::{
    app::Command,
    ui::{
        controls::{pressable, quiet},
        text::{size, t, t_with},
        theme::{colors, letters},
    },
};

/// How wide the map is for its height. Boxes are near to squares when it is about that.
const SHAPE: f64 = 1.6;
const HEIGHT: f32 = 380.;
/// Smaller ones could not be hit, and go together.
const SMALLEST: f64 = 0.004;

/// A box on the map, in parts of its width and height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// One box for each of `sizes`, which are sorted, the largest first. They fill the map in rows of near squares.
pub(super) fn areas(sizes: &[u64]) -> Vec<Area> {
    let total: u64 = sizes.iter().sum();
    if total == 0 {
        return Vec::new();
    }
    let sizes: Vec<f64> = sizes.iter().map(|size| *size as f64 / total as f64 * SHAPE).collect();
    let (mut x, mut y, mut width, mut height) = (0.0, 0.0, SHAPE, 1.0);
    let (mut done, mut rest) = (Vec::with_capacity(sizes.len()), &sizes[..]);
    while !rest.is_empty() {
        // Rows go along the shorter side of what is left.
        let side = f64::min(width, height);
        let mut count = 1;
        while count < rest.len() && longest(&rest[..=count], side) <= longest(&rest[..count], side) {
            count += 1;
        }
        let row = &rest[..count];
        let depth = row.iter().sum::<f64>() / side;
        let mut along = 0.0;
        for size in row {
            let length = size / depth;
            let (x, y, width, height) =
                if width >= height { (x, y + along, depth, length) } else { (x + along, y, length, depth) };
            done.push(Area { x: x / SHAPE, y, width: width / SHAPE, height });
            along += length;
        }
        if width >= height {
            (x, width) = (x + depth, width - depth);
        } else {
            (y, height) = (y + depth, height - depth);
        }
        rest = &rest[count..];
    }
    done
}

/// How far the worst box of a row is from a square.
fn longest(row: &[f64], side: f64) -> f64 {
    let depth = row.iter().sum::<f64>() / side;
    let shape = |size: &f64| {
        let length = size / depth;
        f64::max(length / depth, depth / length)
    };
    row.iter().map(shape).fold(0.0, f64::max)
}

/// The parts that get a box, and the bytes of all others together.
pub(super) fn shown(space: &Space) -> (&[Part], u64) {
    let all: u64 = space.parts.iter().map(|part| part.total.bytes).sum::<u64>().max(space.total.bytes);
    let is_seen = |part: &Part| part.total.bytes > 0 && part.total.bytes as f64 >= all as f64 * SMALLEST;
    let parts = &space.parts[..space.parts.partition_point(is_seen)];
    (parts, all - parts.iter().map(|part| part.total.bytes).sum::<u64>())
}

impl SpaceView {
    pub(super) fn map(&self, space: &Space, cx: &mut Context<Self>) -> AnyElement {
        let (parts, others) = shown(space);
        let mut sizes: Vec<u64> = parts.iter().map(|part| part.total.bytes).collect();
        // Last, also when it is not the smallest.
        sizes.extend((others > 0).then_some(others));
        let boxes = areas(&sizes).into_iter().enumerate();
        let boxes: Vec<_> = boxes.map(|(at, area)| self.part(at, area, parts.get(at), sizes[at], cx)).collect();
        let map = div()
            .id("space-map")
            .debug_selector(|| "space-map".into())
            .flex_1()
            .min_w(px(320.))
            .h(px(HEIGHT))
            .relative()
            .children(boxes);
        let files = space.largest.iter().enumerate().map(|(at, file)| {
            let (path, bytes) = (file.path.clone(), size(file.rank));
            let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
            let folder = path.parent().map(|folder| folder.to_string_lossy().into_owned()).unwrap_or_default();
            let label = [t_with("tools.space.show_file", &name), bytes.clone()].join(", ");
            let colors = colors(cx);
            pressable(("space-file", at), label, cx)
                .debug_selector(|| format!("space-file-{at}"))
                .min_h(px(46.))
                .px(px(8.))
                .gap(px(12.))
                .rounded(px(10.))
                .cursor_pointer()
                .hover(move |row| row.bg(colors.raised))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().font_weight(FontWeight(500.)).child(name))
                        .child(div().truncate().text_size(letters(12.5, cx)).text_color(colors.muted).child(folder)),
                )
                .child(div().flex_none().text_color(colors.muted).child(bytes))
                .on_click(cx.listener(move |view, _, window, cx| view.send(Command::Reveal(path.clone()), window, cx)))
        });
        let files: Vec<_> = files.collect();
        let list = div()
            .id("space-files")
            .role(gpui::Role::List)
            .aria_label(t("tools.space.largest"))
            .flex_1()
            .min_w(px(280.))
            .child(div().py(px(6.)).font_weight(FontWeight(650.)).child(t("tools.space.largest")))
            .children(files);
        let both = div().flex().flex_wrap().items_start().gap(px(16.)).pr(px(10.)).child(map).child(list);
        div().flex_1().min_h_0().child(both).overflow_y_scrollbar().into_any_element()
    }

    /// Without a `part` it stands for all that are too small to be seen.
    fn part(&self, at: usize, area: Area, part: Option<&Part>, bytes: u64, cx: &mut Context<Self>) -> AnyElement {
        let colors = colors(cx);
        let name = part.map_or_else(
            || t("tools.space.others").to_owned(),
            |part| part.path.file_name().unwrap_or(part.path.as_os_str()).to_string_lossy().into_owned(),
        );
        let is_folder = part.is_some_and(|part| part.is_folder);
        let content = div()
            .size_full()
            .p(px(7.))
            .overflow_hidden()
            .child(div().truncate().font_weight(FontWeight(600.)).child(name.clone()))
            .child(div().truncate().text_size(letters(12.5, cx)).text_color(colors.muted).child(size(bytes)));
        let place = div()
            .absolute()
            .left(relative(area.x as f32))
            .top(relative(area.y as f32))
            .w(relative(area.width as f32))
            .h(relative(area.height as f32))
            .p(px(1.5));
        let Some(part) = part else {
            return place.child(content.border_1().border_color(colors.line).rounded(px(8.))).into_any_element();
        };
        let (path, label) = (part.path.clone(), [name, size(bytes)].join(", "));
        let label = if is_folder { t_with("tools.space.look_into", label) } else { label };
        let box_ = pressable(("space-part", at), label, cx)
            .debug_selector(|| format!("space-part-{at}"))
            .size_full()
            .rounded(px(8.))
            .overflow_hidden()
            .cursor_pointer()
            .bg(if is_folder { colors.selected } else { quiet(cx) })
            .hover(move |part| part.bg(colors.raised))
            .child(content)
            .on_click(cx.listener(move |view, _, window, cx| match is_folder {
                true => view.go_into(path.clone(), cx),
                false => view.send(Command::Reveal(path.clone()), window, cx),
            }));
        place.child(box_).into_any_element()
    }
}
