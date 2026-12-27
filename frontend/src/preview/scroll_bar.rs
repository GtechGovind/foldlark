//! Tells the scroll bar where a text is, and remembers where the user drags it.

use std::{cell::Cell, rc::Rc};

use gpui::{Bounds, Pixels, Point, Size, point, px, size};
use gpui_component::scroll::ScrollbarHandle;

#[derive(Clone, Default)]
pub struct Bar(Rc<State>);

#[derive(Default)]
struct State {
    view: Cell<Bounds<Pixels>>,
    /// Height of everything. Only an estimate when the text is not all in memory.
    height: Cell<Pixels>,
    offset: Cell<Pixels>,
    dragged_to: Cell<Option<f32>>,
}

impl Bar {
    /// `part` is 0 at the start and 1 at the end.
    pub fn set(&self, view: Bounds<Pixels>, height: Pixels, part: f32) {
        self.0.view.set(view);
        self.0.height.set(height);
        self.0.offset.set(-self.hidden() * part);
    }

    /// Where the user dragged it since the last call, from 0 to 1.
    pub fn take_drag(&self) -> Option<f32> {
        self.0.dragged_to.take()
    }

    fn hidden(&self) -> Pixels {
        (self.0.height.get() - self.0.view.get().size.height).max(px(0.))
    }
}

impl ScrollbarHandle for Bar {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.0.view.get()
    }

    fn offset(&self) -> Point<Pixels> {
        point(px(0.), self.0.offset.get())
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        if self.hidden() > px(0.) {
            self.0.offset.set(offset.y);
            self.0.dragged_to.set(Some((-offset.y / self.hidden()).clamp(0., 1.)));
        }
    }

    fn content_size(&self) -> Size<Pixels> {
        size(self.0.view.get().size.width, self.0.height.get())
    }
}
