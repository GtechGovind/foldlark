//! Tells a scroll bar where a file is, and remembers where the user drags it.

use std::{cell::Cell, rc::Rc};

use gpui::{Along, Axis, Bounds, Pixels, Point, Size, point, px, size};
use gpui_component::scroll::ScrollbarHandle;

/// The bar beside a file, or the one below it.
#[derive(Clone)]
pub struct Bar(Rc<State>);

struct State {
    axis: Axis,
    view: Cell<Bounds<Pixels>>,
    /// Length of everything. Only an estimate when the text is not all in memory.
    length: Cell<Pixels>,
    offset: Cell<Pixels>,
    dragged_to: Cell<Option<f32>>,
}

impl Bar {
    pub fn new(axis: Axis) -> Self {
        Self(Rc::new(State {
            axis,
            view: Cell::default(),
            length: Cell::default(),
            offset: Cell::default(),
            dragged_to: Cell::default(),
        }))
    }

    /// `part` is 0 at the start and 1 at the end.
    pub fn set(&self, view: Bounds<Pixels>, length: Pixels, part: f32) {
        self.0.view.set(view);
        self.0.length.set(length);
        self.0.offset.set(-self.hidden() * part);
    }

    /// Where the user dragged it since the last call, from 0 to 1.
    pub fn take_drag(&self) -> Option<f32> {
        self.0.dragged_to.take()
    }

    fn hidden(&self) -> Pixels {
        (self.0.length.get() - self.0.view.get().size.along(self.0.axis)).max(px(0.))
    }
}

impl ScrollbarHandle for Bar {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.0.view.get()
    }

    fn offset(&self) -> Point<Pixels> {
        point(px(0.), px(0.)).apply_along(self.0.axis, |_| self.0.offset.get())
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        if self.hidden() > px(0.) {
            let offset = offset.along(self.0.axis);
            self.0.offset.set(offset);
            self.0.dragged_to.set(Some((-offset / self.hidden()).clamp(0., 1.)));
        }
    }

    fn content_size(&self) -> Size<Pixels> {
        let view = self.0.view.get().size;
        size(view.width, view.height).apply_along(self.0.axis, |_| self.0.length.get())
    }
}
