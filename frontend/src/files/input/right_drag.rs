//! Dragging with the right button: letting go asks what to do.

use std::rc::Rc;

use backend_core::{items::ItemPath, navigation::Place, operations::check_target};
use gpui::{App, Context, Global, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels, Point, Window};

use crate::files::{FolderView, input::drag::How};
use crate::menus::{self, Dropped};

/// Files dragged with the right button. Unlike a normal drag it stays inside the app.
pub struct RightDrag(pub Vec<ItemPath>);

impl Global for RightDrag {}

impl FolderView {
    pub(in crate::files) fn start_right_drag(&mut self, cx: &mut Context<Self>) {
        let files = self.selected();
        if !files.is_empty() && matches!(self.place, Place::Folder(_)) {
            cx.set_global(RightDrag(files));
        }
    }

    pub(in crate::files) fn right_drag_moved(
        &mut self,
        event: &MouseMoveEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(RightDrag(files)) = cx.try_global::<RightDrag>() else { return };
        // The button was let go where we could not see it.
        if event.pressed_button != Some(MouseButton::Right) {
            self.pointer.over = None;
            Self::end_right_drag(cx);
            return cx.notify();
        }
        let files = files.clone();
        let is_here = self.is_over_list(event.position);
        self.hold_over(&files, event.position, is_here, window, cx);
    }

    /// Asks what to do with files dragged here with the right button. False when there are none.
    pub(in crate::files) fn right_dropped(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(RightDrag(files)) = cx.try_global::<RightDrag>() else { return false };
        let files = files.clone();
        self.pointer.press = None;
        Self::end_right_drag(cx);
        let over = self.pointer.over.take().filter(|_| self.is_over_list(event.position));
        if let Some((over, to)) = over.and_then(|over| self.target(over.folder).map(|to| (over, to))) {
            if over.how == Ok(How::Give) {
                self.work(How::Give, files, to, window, cx);
            } else if check_target(&files, &to).is_ok() {
                self.open_drop_menu(over.at, files, to, window, cx);
            }
        }
        cx.notify();
        true
    }

    /// The other pane has to see the end too, so it goes away after this event.
    fn end_right_drag(cx: &mut Context<Self>) {
        cx.defer(|cx| {
            if cx.has_global::<RightDrag>() {
                cx.remove_global::<RightDrag>();
            }
        });
    }

    pub(in crate::files) fn is_over_list(&self, at: Point<Pixels>) -> bool {
        self.scroll.0.borrow().base_handle.bounds().contains(&at)
    }

    fn open_drop_menu(
        &self,
        at: Point<Pixels>,
        files: Vec<ItemPath>,
        to: ItemPath,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (this, run) = (cx.weak_entity(), self.run.clone());
        // After this event, because the menu listens to the mouse too.
        window.defer(cx, move |window, cx| {
            let (dragged, target) = (files.clone(), to.clone());
            let heard = Rc::new(move |dropped, window: &mut Window, cx: &mut App| {
                let how = match dropped {
                    Dropped::Copy => How::Copy,
                    Dropped::Move => How::Move,
                    Dropped::Link => How::Link,
                };
                // The pane may be closed by now.
                let _ = this.update(cx, |this, cx| this.work(how, files.clone(), to.clone(), window, cx));
            });
            menus::show_drop(dragged, target, at, heard, run, window, cx);
        });
    }
}
