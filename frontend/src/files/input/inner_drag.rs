//! Drags that Windows does not know of: with the right button, where letting go asks what to do, and out of an
//! open archive, whose files are not on the disk yet.

use backend_core::{items::ItemPath, navigation::Place, operations::check_target};
use backend_engine::operations::Fetched;
use gpui::{
    AnyElement, App, Context, DismissEvent, Entity, Focusable, Global, IntoElement, MouseButton, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, Point, Subscription, Window, anchored, deferred,
};
use gpui_component::menu::{PopupMenu, PopupMenuItem};

use crate::app::{Command, FileWork};
use crate::files::{FolderView, input::drag::How};
use crate::ui::text::t;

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

/// The small menu after a drag with the right button.
pub struct DropMenu {
    at: Point<Pixels>,
    menu: Entity<PopupMenu>,
    _dismiss: Subscription,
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
        if !files.is_empty() && matches!(self.place, Place::Folder(_)) {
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
        if let Some((over, to)) = over.and_then(|over| self.target(over.folder).map(|to| (over, to)))
            && check_target(&files, &to).is_ok()
        {
            match over.how {
                Ok(how) if is_left => self.work(how, files, to, window, cx),
                _ if is_left || self.is_read_only() => {}
                _ => self.open_drop_menu(over.at, files, is_packed, to, window, cx),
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

    fn open_drop_menu(
        &mut self,
        at: Point<Pixels>,
        files: Vec<ItemPath>,
        is_packed: bool,
        to: ItemPath,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let this = cx.weak_entity();
        let menu = PopupMenu::build(window, cx, |mut menu, _, _| {
            let all = [
                ("files.drop.copy_here", How::Copy),
                ("files.drop.move_here", How::Move),
                ("files.drop.link_here", How::Link),
            ];
            // Files in an archive can only be copied out of it.
            for (text, how) in all.into_iter().take(if is_packed { 1 } else { 3 }) {
                let (this, files, to) = (this.clone(), files.clone(), to.clone());
                menu = menu.item(PopupMenuItem::new(t(text)).on_click(move |_, window, cx| {
                    // The pane may be closing.
                    let _ = this.update(cx, |this, cx| this.work(how, files.clone(), to.clone(), window, cx));
                }));
            }
            menu.separator().item(PopupMenuItem::new(t("files.drop.cancel")).on_click(|_, _, _| {}))
        });
        menu.focus_handle(cx).focus(window, cx);
        let dismiss = cx.subscribe_in(&menu, window, |this, _, _: &DismissEvent, window, cx| {
            this.pointer.menu = None;
            this.focus(window, cx);
            cx.notify();
        });
        self.pointer.menu = Some(DropMenu { at, menu, _dismiss: dismiss });
    }

    pub(in crate::files) fn drop_menu(&self) -> Option<AnyElement> {
        let menu = self.pointer.menu.as_ref()?;
        Some(deferred(anchored().position(menu.at).snap_to_window().child(menu.menu.clone())).into_any_element())
    }
}
