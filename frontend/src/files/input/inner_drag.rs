//! Drags that Windows does not know of: with the right button, where letting go asks what to do, and out of an
//! open archive, whose files are not on the disk yet.

use std::rc::Rc;

use backend_core::{items::ItemPath, navigation::Place, operations::check_target};
use backend_engine::operations::Fetched;
use gpui::{App, Context, Global, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels, Point, Window};

use crate::app::{Command, FileWork};
use crate::files::{FolderView, input::drag::How};
use crate::menus::{self, DropRequest, Dropped};

/// Files dragged inside the app. Files of an archive are only taken out of it when they leave the window, and
/// then Windows takes the drag over.
pub struct InnerDrag {
    pub files: Vec<ItemPath>,
    button: MouseButton,
    /// They are in an archive.
    pub is_packed: bool,
    /// They are being taken out now.
    pub is_asked: bool,
}

impl Global for InnerDrag {}

impl InnerDrag {
    /// Whether files are dragged this way now, and over this window. `None` when they are not.
    pub fn is_over(event: &MouseMoveEvent, window: &Window, cx: &App) -> Option<bool> {
        let drag = cx.try_global::<Self>().filter(|drag| event.pressed_button == Some(drag.button))?;
        Some(drag.button != MouseButton::Left || is_in_window(event.position, window, cx))
    }
}

/// Whether the pointer is over our window, and not over another app.
#[cfg(not(test))]
fn is_in_window(_: Point<Pixels>, _: &Window, cx: &App) -> bool {
    crate::app::Backend::engine(cx).shell.is_over_own_window()
}

/// The real pointer is somewhere else in a test.
#[cfg(test)]
fn is_in_window(at: Point<Pixels>, window: &Window, _: &App) -> bool {
    gpui::Bounds::new(Point::default(), window.viewport_size()).contains(&at)
}

impl FolderView {
    pub(in crate::files) fn start_inner_drag(&mut self, button: MouseButton, cx: &mut Context<Self>) {
        let files = self.selected();
        if !files.is_empty() && matches!(self.place, Place::Folder(_) | Place::List(_)) {
            cx.set_global(InnerDrag { files, button, is_packed: self.rows.archive.is_some(), is_asked: false });
        }
    }

    pub(in crate::files) fn inner_drag_moved(
        &mut self,
        event: &MouseMoveEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = cx.try_global::<InnerDrag>() else { return };
        // The button was let go where we could not see it.
        if event.pressed_button != Some(drag.button) {
            self.pointer.over = None;
            Self::end_inner_drag(cx);
            return cx.notify();
        }
        let (files, is_left, is_asked) = (drag.files.clone(), drag.button == MouseButton::Left, drag.is_asked);
        let is_in = !is_left || is_in_window(event.position, window, cx);
        if !is_in && !is_asked {
            cx.global_mut::<InnerDrag>().is_asked = true;
            let work = FileWork::Fetch { items: files.clone(), reason: Fetched::Drag };
            self.ask(Command::Work(work), window, cx);
        }
        let is_here = is_in && self.is_over_list(event.position);
        self.hold_over(&files, event.position, is_here, window, cx);
    }

    /// Ends such a drag: with the right button by asking what to do. False when there is none.
    pub(in crate::files) fn inner_dropped(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(drag) = cx.try_global::<InnerDrag>().filter(|drag| drag.button == event.button) else { return false };
        let (files, is_packed, is_left) = (drag.files.clone(), drag.is_packed, drag.button == MouseButton::Left);
        self.pointer.press = None;
        Self::end_inner_drag(cx);
        let is_here = self.is_over_list(event.position) && (!is_left || is_in_window(event.position, window, cx));
        let over = self.pointer.over.take().filter(|_| is_here);
        if let Some((over, to)) = over.and_then(|over| self.target(over.folder).map(|to| (over, to))) {
            match over.how {
                Ok(How::Give) => self.work(How::Give, files, to, window, cx),
                _ if check_target(&files, &to).is_err() => {}
                Ok(how) if is_left => self.work(how, files, to, window, cx),
                _ if is_left || self.is_read_only() => {}
                _ => {
                    let (position, run) = (over.at, self.run.clone());
                    self.open_drop_menu(DropRequest { files, is_packed, to, position, run }, window, cx);
                }
            }
        }
        cx.notify();
        true
    }

    /// The other pane has to see the end too, so it goes away after this event.
    fn end_inner_drag(cx: &mut Context<Self>) {
        cx.defer(|cx| {
            if cx.has_global::<InnerDrag>() {
                cx.remove_global::<InnerDrag>();
            }
        });
    }

    pub(in crate::files) fn is_over_list(&self, at: Point<Pixels>) -> bool {
        self.scroll.0.borrow().base_handle.bounds().contains(&at)
    }

    fn open_drop_menu(&self, request: DropRequest, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        // After this event, because the menu listens to the mouse too.
        window.defer(cx, move |window, cx| {
            let (files, to) = (request.files.clone(), request.to.clone());
            let heard = Rc::new(move |dropped, window: &mut Window, cx: &mut App| {
                let how = match dropped {
                    Dropped::Copy => How::Copy,
                    Dropped::Move => How::Move,
                    Dropped::Link => How::Link,
                };
                // The pane may be closed by now.
                let _ = this.update(cx, |this, cx| this.work(how, files.clone(), to.clone(), window, cx));
            });
            menus::show_drop(request, heard, window, cx);
        });
    }
}
