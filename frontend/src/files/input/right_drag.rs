//! Dragging with the right button: letting go asks what to do.

use backend_core::{items::ItemPath, navigation::Place, operations::check_target};
use gpui::{
    AnyElement, Context, DismissEvent, Entity, Focusable, Global, IntoElement, MouseButton, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, Point, Subscription, Window, anchored, deferred,
};
use gpui_component::menu::{PopupMenu, PopupMenuItem};

use crate::files::{FolderView, input::drag::How};
use crate::ui::text::t;

/// Files dragged with the right button. Unlike a normal drag it stays inside the app.
pub struct RightDrag(pub Vec<ItemPath>);

impl Global for RightDrag {}

/// The small menu after a drag with the right button.
pub struct DropMenu {
    at: Point<Pixels>,
    menu: Entity<PopupMenu>,
    _dismiss: Subscription,
}

impl FolderView {
    pub(in crate::files) fn start_right_drag(&mut self, cx: &mut Context<Self>) {
        let files = self.selected();
        if !files.is_empty() && matches!(self.place, Place::Folder(_) | Place::List(_)) {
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
        if let Some((over, to)) = over.and_then(|over| self.target(over.folder).map(|to| (over, to)))
            && check_target(&files, &to).is_ok()
        {
            self.open_drop_menu(over.at, files, to, window, cx);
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
        &mut self,
        at: Point<Pixels>,
        files: Vec<ItemPath>,
        to: ItemPath,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let this = cx.weak_entity();
        let menu = PopupMenu::build(window, cx, |mut menu, _, _| {
            for (text, how) in [
                ("files.drop.copy_here", How::Copy),
                ("files.drop.move_here", How::Move),
                ("files.drop.link_here", How::Link),
            ] {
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
